//! H.264 from the graphics chip through Vulkan. On Linux it is the way to NVIDIA's encoder that comes with the ordinary
//! driver; Intel and AMD are asked through VA-API first, where more of their chips and drivers can do it (chip.rs).
//! One picture goes in and comes out again before the next, and each one only needs the one before.

use std::ffi::{c_void, CStr};
use std::sync::{Arc, Weak};

use ash::khr::{video_encode_queue, video_queue};
use ash::vk::{self, native::*};
use parking_lot::Mutex;

use crate::chip::{Encode, Out, Planes, Took};
use crate::h264;

/// Longer than this a picture never takes, so the driver hangs.
const PICTURE_IN: u64 = 1_000_000_000;
/// Frame numbers and picture order both count to here and begin again (8 bits).
const ROUND: u32 = 256;
/// In place of a picture that isn't there (STD_VIDEO_H264_NO_REFERENCE_PICTURE).
const NOTHING: u8 = 0xff;
const COLOR: vk::ImageAspectFlags = vk::ImageAspectFlags::COLOR;
const INPUT: vk::Format = vk::Format::G8_B8R8_2PLANE_420_UNORM;

type Fail = String;

fn vk_err(what: &'static str) -> impl Fn(vk::Result) -> Fail {
    move |e| format!("{what}: {e}")
}

/// Which kind of H.264 is made. The parts point at each other, so it stays where it is.
struct Profile {
    info: vk::VideoProfileInfoKHR<'static>,
    h264: vk::VideoEncodeH264ProfileInfoKHR<'static>,
    usage: vk::VideoEncodeUsageInfoKHR<'static>,
}
// SAFETY: the pointers inside only lead to the other parts, which nobody changes.
unsafe impl Send for Profile {}
unsafe impl Sync for Profile {}

impl Profile {
    fn new(idc: StdVideoH264ProfileIdc) -> Box<Profile> {
        let mut p = Box::new(Profile {
            info: vk::VideoProfileInfoKHR::default()
                .video_codec_operation(vk::VideoCodecOperationFlagsKHR::ENCODE_H264)
                .chroma_subsampling(vk::VideoChromaSubsamplingFlagsKHR::TYPE_420)
                .luma_bit_depth(vk::VideoComponentBitDepthFlagsKHR::TYPE_8)
                .chroma_bit_depth(vk::VideoComponentBitDepthFlagsKHR::TYPE_8),
            h264: vk::VideoEncodeH264ProfileInfoKHR::default().std_profile_idc(idc),
            usage: vk::VideoEncodeUsageInfoKHR::default()
                .video_usage_hints(vk::VideoEncodeUsageFlagsKHR::CONFERENCING)
                .tuning_mode(vk::VideoEncodeTuningModeKHR::LOW_LATENCY),
        });
        p.h264.p_next = &p.usage as *const _ as *const c_void;
        p.info.p_next = &p.h264 as *const _ as *const c_void;
        p
    }
}

/// The chip, opened once for all encoders.
struct Chip {
    _entry: ash::Entry,
    instance: ash::Instance,
    device: ash::Device,
    video: video_queue::Device,
    encode: video_encode_queue::Device,
    memory: vk::PhysicalDeviceMemoryProperties,
    name: String,
    /// The part of the chip that compresses, and the one that copies when the first can't.
    family: u32,
    copies: Option<u32>,
    queues: Mutex<(vk::Queue, Option<vk::Queue>)>,
    /// The driver can say that a picture failed.
    says_failed: bool,
    profile: Box<Profile>,
    limits: Limits,
}

#[derive(Clone, Copy)]
struct Limits {
    smallest: vk::Extent2D,
    largest: vk::Extent2D,
    grain: vk::Extent2D,
    offset: u64,
    size: u64,
    bitrate: u64,
    level: StdVideoH264LevelIdc,
    mode: vk::VideoEncodeRateControlModeFlagsKHR,
    std_header: vk::ExtensionProperties,
    dpb: vk::Format,
}

impl Drop for Chip {
    fn drop(&mut self) {
        // SAFETY: every encoder holds the chip, so nothing made from it is left.
        unsafe {
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

impl Chip {
    fn shared() -> Result<Arc<Chip>, Fail> {
        static CHIP: Mutex<Weak<Chip>> = Mutex::new(Weak::new());
        let mut kept = CHIP.lock();
        if let Some(chip) = kept.upgrade() {
            return Ok(chip);
        }
        let chip = Arc::new(Chip::new()?);
        *kept = Arc::downgrade(&chip);
        Ok(chip)
    }

    fn new() -> Result<Chip, Fail> {
        // SAFETY: the system's own Vulkan, used as its documentation says.
        unsafe {
            let entry = ash::Entry::load().map_err(|_| "there is no Vulkan here".to_string())?;
            let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_3);
            let instance = entry.create_instance(&vk::InstanceCreateInfo::default().application_info(&app), None).map_err(vk_err("Vulkan doesn't start"))?;
            let mut why = "no graphics chip compresses H.264 through Vulkan".to_string();
            for physical in instance.enumerate_physical_devices().unwrap_or_default() {
                match Self::on(&entry, &instance, physical) {
                    Ok(Some(chip)) => return Ok(chip),
                    Ok(None) => {}
                    Err(e) => why = e,
                }
            }
            instance.destroy_instance(None);
            Err(why)
        }
    }

    /// Nothing when this one doesn't compress H.264 at all.
    unsafe fn on(entry: &ash::Entry, instance: &ash::Instance, physical: vk::PhysicalDevice) -> Result<Option<Chip>, Fail> {
        let about = instance.get_physical_device_properties(physical);
        if about.device_type == vk::PhysicalDeviceType::CPU || about.api_version < vk::API_VERSION_1_3 {
            return Ok(None);
        }
        let needs: [&CStr; 3] = [video_queue::NAME, video_encode_queue::NAME, ash::khr::video_encode_h264::NAME];
        let has = instance.enumerate_device_extension_properties(physical).map_err(vk_err("extensions"))?;
        if !needs.iter().all(|n| has.iter().any(|h| h.extension_name_as_c_str() == Ok(*n))) {
            return Ok(None);
        }
        let name = about.device_name_as_c_str().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();

        let count = instance.get_physical_device_queue_family_properties2_len(physical);
        let mut video = vec![vk::QueueFamilyVideoPropertiesKHR::default(); count];
        let mut status = vec![vk::QueueFamilyQueryResultStatusPropertiesKHR::default(); count];
        let mut families: Vec<_> = video.iter_mut().zip(&mut status).map(|(v, s)| vk::QueueFamilyProperties2::default().push_next(v).push_next(s)).collect();
        instance.get_physical_device_queue_family_properties2(physical, &mut families);
        let flags: Vec<_> = families.iter().map(|f| f.queue_family_properties.queue_flags).collect();
        drop(families);
        let Some(family) = (0..count).find(|&i| {
            flags[i].contains(vk::QueueFlags::VIDEO_ENCODE_KHR) && video[i].video_codec_operations.contains(vk::VideoCodecOperationFlagsKHR::ENCODE_H264)
        }) else {
            return Ok(None);
        };
        let can_copy = |f: vk::QueueFlags| f.intersects(vk::QueueFlags::TRANSFER | vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE);
        let copies = if can_copy(flags[family]) { None } else { Some((0..count).find(|&i| can_copy(flags[i])).ok_or("nothing copies the picture")? as u32) };
        let says_failed = status[family].query_result_status_support == vk::TRUE;
        let family = family as u32;

        let (profile, limits) = Self::limits(entry, instance, physical)?;

        let one = [1.0f32];
        let mut queues = vec![vk::DeviceQueueCreateInfo::default().queue_family_index(family).queue_priorities(&one)];
        queues.extend(copies.map(|c| vk::DeviceQueueCreateInfo::default().queue_family_index(c).queue_priorities(&one)));
        let names = needs.map(|n| n.as_ptr());
        let mut newer = vk::PhysicalDeviceVulkan13Features::default().synchronization2(true);
        let device = instance
            .create_device(physical, &vk::DeviceCreateInfo::default().queue_create_infos(&queues).enabled_extension_names(&names).push_next(&mut newer), None)
            .map_err(vk_err("the chip doesn't open"))?;
        Ok(Some(Chip {
            video: video_queue::Device::new(instance, &device),
            encode: video_encode_queue::Device::new(instance, &device),
            memory: instance.get_physical_device_memory_properties(physical),
            queues: Mutex::new((device.get_device_queue(family, 0), copies.map(|c| device.get_device_queue(c, 0)))),
            _entry: entry.clone(),
            instance: instance.clone(),
            device,
            name,
            family,
            copies,
            says_failed,
            profile,
            limits,
        }))
    }

    /// The plainest kind of H.264 the driver makes, as every client reads that one, and what it can do there.
    unsafe fn limits(entry: &ash::Entry, instance: &ash::Instance, physical: vk::PhysicalDevice) -> Result<(Box<Profile>, Limits), Fail> {
        let ask = video_queue::Instance::new(entry, instance);
        let mut why = String::new();
        for idc in [
            StdVideoH264ProfileIdc_STD_VIDEO_H264_PROFILE_IDC_BASELINE,
            StdVideoH264ProfileIdc_STD_VIDEO_H264_PROFILE_IDC_MAIN,
            StdVideoH264ProfileIdc_STD_VIDEO_H264_PROFILE_IDC_HIGH,
        ] {
            let profile = Profile::new(idc);
            let mut h264 = vk::VideoEncodeH264CapabilitiesKHR::default();
            let mut encode = vk::VideoEncodeCapabilitiesKHR::default();
            let mut all = vk::VideoCapabilitiesKHR::default().push_next(&mut encode).push_next(&mut h264);
            if let Err(e) = (ask.fp().get_physical_device_video_capabilities_khr)(physical, &profile.info, &mut all).result() {
                why = format!("profile {idc}: {e}");
                continue;
            }
            let (smallest, largest, grain) = (all.min_coded_extent, all.max_coded_extent, all.picture_access_granularity);
            let (offset, size, slots, std_header) =
                (all.min_bitstream_buffer_offset_alignment, all.min_bitstream_buffer_size_alignment, all.max_dpb_slots, all.std_header_version);
            let feedback = vk::VideoEncodeFeedbackFlagsKHR::BITSTREAM_BUFFER_OFFSET | vk::VideoEncodeFeedbackFlagsKHR::BITSTREAM_BYTES_WRITTEN;
            if slots < 2 || h264.max_p_picture_l0_reference_count < 1 || h264.requires_gop_remaining_frames == vk::TRUE || !encode.supported_encode_feedback_flags.contains(feedback) {
                why = format!("profile {idc}: not what a call needs");
                continue;
            }
            let modes = encode.rate_control_modes;
            let Some(mode) = [vk::VideoEncodeRateControlModeFlagsKHR::CBR, vk::VideoEncodeRateControlModeFlagsKHR::VBR].into_iter().find(|m| modes.contains(*m)) else {
                why = "the driver doesn't keep to a bitrate".into();
                continue;
            };
            let formats = |usage| Self::formats(&ask, physical, &profile, usage);
            if !formats(vk::ImageUsageFlags::VIDEO_ENCODE_SRC_KHR | vk::ImageUsageFlags::TRANSFER_DST)?.contains(&INPUT) {
                why = "the driver takes no ordinary picture".into();
                continue;
            }
            let dpb = *formats(vk::ImageUsageFlags::VIDEO_ENCODE_DPB_KHR)?.first().ok_or("the driver keeps no pictures")?;
            let (bitrate, level) = (encode.max_bitrate, h264.max_level_idc);
            return Ok((profile, Limits { smallest, largest, grain, offset, size, bitrate, level, mode, std_header, dpb }));
        }
        Err(why)
    }

    unsafe fn formats(ask: &video_queue::Instance, physical: vk::PhysicalDevice, profile: &Profile, usage: vk::ImageUsageFlags) -> Result<Vec<vk::Format>, Fail> {
        let mut list = vk::VideoProfileListInfoKHR::default().profiles(std::slice::from_ref(&profile.info));
        let about = vk::PhysicalDeviceVideoFormatInfoKHR::default().image_usage(usage).push_next(&mut list);
        let get = ask.fp().get_physical_device_video_format_properties_khr;
        let mut count = 0;
        get(physical, &about, &mut count, std::ptr::null_mut()).result().map_err(vk_err("formats"))?;
        let mut all = vec![vk::VideoFormatPropertiesKHR::default(); count as usize];
        get(physical, &about, &mut count, all.as_mut_ptr()).result().map_err(vk_err("formats"))?;
        Ok(all.iter().filter(|f| f.image_tiling == vk::ImageTiling::OPTIMAL).map(|f| f.format).collect())
    }

    /// Memory of a kind the thing allows, the wanted properties first and then the ones it must have.
    unsafe fn memory(&self, needs: vk::MemoryRequirements, wish: vk::MemoryPropertyFlags, must: vk::MemoryPropertyFlags) -> Result<vk::DeviceMemory, Fail> {
        let find = |flags: vk::MemoryPropertyFlags| {
            (0..self.memory.memory_type_count).find(|&i| needs.memory_type_bits & 1 << i != 0 && self.memory.memory_types[i as usize].property_flags.contains(flags))
        };
        let kind = find(wish | must).or_else(|| find(must)).ok_or("no fitting memory")?;
        self.device.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(needs.size).memory_type_index(kind), None).map_err(vk_err("memory"))
    }
}

/// How fast the bits may come, told to the driver again with every picture.
#[derive(Clone, Copy, PartialEq)]
struct Pace {
    bitrate: u64,
    fps: u32,
}

struct Encoder {
    chip: Arc<Chip>,
    size: (usize, usize),
    /// The same in whole blocks of 16, which is what gets compressed; the rest is cut off again by whoever reads it.
    whole: (usize, usize),
    session: vk::VideoSessionKHR,
    parameters: vk::VideoSessionParametersKHR,
    /// What a reader needs before a key picture.
    header: Vec<u8>,
    memories: Vec<vk::DeviceMemory>,
    input: vk::Image,
    input_view: vk::ImageView,
    kept: vk::Image,
    kept_views: [vk::ImageView; 2],
    way: vk::Buffer,
    way_at: *mut u8,
    bits: vk::Buffer,
    bits_at: *const u8,
    bits_size: u64,
    queries: vk::QueryPool,
    pools: [vk::CommandPool; 2],
    commands: [vk::CommandBuffer; 2],
    copied: vk::Semaphore,
    done: vk::Fence,
    /// What the driver goes by now, nothing before the first picture.
    pace: Option<Pace>,
    wanted: Pace,
    /// Pictures since the last key picture, which one in `kept_views` is the last, and how many key pictures there were.
    since_key: u32,
    last: usize,
    keys: u16,
    /// A picture never came back: the driver may still write, so nothing is given back.
    hangs: bool,
    out: Out,
}
// SAFETY: one thread at a time uses it, and the shared queues are behind a lock.
unsafe impl Send for Encoder {}

pub fn open(size: (u32, u32), fps: u32, bitrate: u32, out: Out) -> Result<Box<dyn Encode>, String> {
    let chip = Chip::shared()?;
    let name = chip.name.clone();
    // SAFETY: made and used as Vulkan says; `Encoder` gives back whatever was made when a later step fails.
    let encoder = unsafe { Encoder::new(chip, size, fps, bitrate, out) }?;
    log::info!("video: {name} compresses {}x{} (Vulkan)", size.0, size.1);
    Ok(Box::new(encoder))
}

/// The chip itself, open for as long as this is kept. Why not, when there is none.
#[cfg(target_os = "linux")]
pub fn hold() -> Result<impl Sized, String> {
    Chip::shared()
}

/// Whole blocks of 16, and of what the chip reads at once.
fn blocks(n: u32, grain: u32) -> u32 {
    let grain = if grain.is_power_of_two() { grain.max(16) } else { 16 };
    n.next_multiple_of(grain)
}

/// The lowest level that allows this size at this speed.
fn level(blocks: u32, fps: u32) -> StdVideoH264LevelIdc {
    // blocks in a picture, blocks in a second
    const LEVELS: [(u32, u32, StdVideoH264LevelIdc); 7] = [
        (3600, 108_000, StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_3_1),
        (5120, 216_000, StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_3_2),
        (8192, 245_760, StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_4_1),
        (8704, 522_240, StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_4_2),
        (22_080, 589_824, StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_5_0),
        (36_864, 983_040, StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_5_1),
        (36_864, 2_073_600, StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_5_2),
    ];
    LEVELS.iter().find(|(picture, second, _)| blocks <= *picture && blocks * fps <= *second).map_or(LEVELS[6].2, |l| l.2)
}

impl Encoder {
    unsafe fn new(chip: Arc<Chip>, size: (u32, u32), fps: u32, bitrate: u32, out: Out) -> Result<Encoder, Fail> {
        let limits = chip.limits;
        let whole = (blocks(size.0, limits.grain.width), blocks(size.1, limits.grain.height));
        if size.0 % 2 + size.1 % 2 != 0
            || whole.0 < limits.smallest.width
            || whole.1 < limits.smallest.height
            || whole.0 > limits.largest.width
            || whole.1 > limits.largest.height
        {
            return Err(format!("the chip takes {}x{} to {}x{}", limits.smallest.width, limits.smallest.height, limits.largest.width, limits.largest.height));
        }
        let fps = fps.clamp(1, 240);
        let mut e = Encoder {
            chip: chip.clone(),
            size: (size.0 as usize, size.1 as usize),
            whole: (whole.0 as usize, whole.1 as usize),
            session: vk::VideoSessionKHR::null(),
            parameters: vk::VideoSessionParametersKHR::null(),
            header: vec![],
            memories: vec![],
            input: vk::Image::null(),
            input_view: vk::ImageView::null(),
            kept: vk::Image::null(),
            kept_views: [vk::ImageView::null(); 2],
            way: vk::Buffer::null(),
            way_at: std::ptr::null_mut(),
            bits: vk::Buffer::null(),
            bits_at: std::ptr::null(),
            bits_size: 0,
            queries: vk::QueryPool::null(),
            pools: [vk::CommandPool::null(); 2],
            commands: [vk::CommandBuffer::null(); 2],
            copied: vk::Semaphore::null(),
            done: vk::Fence::null(),
            pace: None,
            wanted: Pace { bitrate: bitrate as u64, fps },
            since_key: 0,
            last: 0,
            keys: 0,
            hangs: false,
            out,
        };
        e.rate(bitrate);
        e.open_session(whole)?;
        e.open_parameters(size, whole, fps)?;
        e.open_pictures(whole)?;
        e.open_commands()?;
        Ok(e)
    }

    unsafe fn open_session(&mut self, whole: (u32, u32)) -> Result<(), Fail> {
        let (chip, limits) = (self.chip.clone(), self.chip.limits);
        let extent = vk::Extent2D { width: whole.0, height: whole.1 };
        let info = vk::VideoSessionCreateInfoKHR::default()
            .queue_family_index(chip.family)
            .video_profile(&chip.profile.info)
            .picture_format(INPUT)
            .max_coded_extent(extent)
            .reference_picture_format(limits.dpb)
            .max_dpb_slots(2)
            .max_active_reference_pictures(1)
            .std_header_version(&limits.std_header);
        let (video, device) = (chip.video.fp(), chip.device.handle());
        (video.create_video_session_khr)(device, &info, std::ptr::null(), &mut self.session).result().map_err(vk_err("encoder"))?;
        let mut count = 0;
        let needs = video.get_video_session_memory_requirements_khr;
        needs(device, self.session, &mut count, std::ptr::null_mut()).result().map_err(vk_err("encoder memory"))?;
        let mut all = vec![vk::VideoSessionMemoryRequirementsKHR::default(); count as usize];
        needs(device, self.session, &mut count, all.as_mut_ptr()).result().map_err(vk_err("encoder memory"))?;
        let mut binds = vec![];
        for need in &all {
            let memory = chip.memory(need.memory_requirements, vk::MemoryPropertyFlags::DEVICE_LOCAL, vk::MemoryPropertyFlags::empty())?;
            self.memories.push(memory);
            binds.push(vk::BindVideoSessionMemoryInfoKHR::default().memory_bind_index(need.memory_bind_index).memory(memory).memory_size(need.memory_requirements.size));
        }
        (video.bind_video_session_memory_khr)(device, self.session, binds.len() as u32, binds.as_ptr()).result().map_err(vk_err("encoder memory"))
    }

    unsafe fn open_parameters(&mut self, size: (u32, u32), whole: (u32, u32), fps: u32) -> Result<(), Fail> {
        let chip = self.chip.clone();
        let kind = chip.profile.h264.std_profile_idc;
        let plain = kind == StdVideoH264ProfileIdc_STD_VIDEO_H264_PROFILE_IDC_BASELINE;

        // pictures come out in the order they go in: without this some readers wait for more before they show one
        let mut vui: StdVideoH264SequenceParameterSetVui = std::mem::zeroed();
        vui.flags.set_bitstream_restriction_flag(1);
        vui.max_num_reorder_frames = 0;
        vui.max_dec_frame_buffering = 1;

        let mut sps: StdVideoH264SequenceParameterSet = std::mem::zeroed();
        sps.flags.set_constraint_set0_flag(plain as u32);
        sps.flags.set_constraint_set1_flag(plain as u32);
        sps.flags.set_direct_8x8_inference_flag(1);
        sps.flags.set_frame_mbs_only_flag(1);
        sps.flags.set_vui_parameters_present_flag(1);
        sps.profile_idc = kind;
        sps.level_idc = level(whole.0 / 16 * (whole.1 / 16), fps).min(chip.limits.level);
        sps.chroma_format_idc = StdVideoH264ChromaFormatIdc_STD_VIDEO_H264_CHROMA_FORMAT_IDC_420;
        sps.log2_max_frame_num_minus4 = ROUND.ilog2() as u8 - 4;
        sps.pic_order_cnt_type = StdVideoH264PocType_STD_VIDEO_H264_POC_TYPE_0;
        sps.log2_max_pic_order_cnt_lsb_minus4 = ROUND.ilog2() as u8 - 4;
        sps.max_num_ref_frames = 1;
        sps.pic_width_in_mbs_minus1 = whole.0 / 16 - 1;
        sps.pic_height_in_map_units_minus1 = whole.1 / 16 - 1;
        if whole != size {
            sps.flags.set_frame_cropping_flag(1);
            sps.frame_crop_right_offset = (whole.0 - size.0) / 2;
            sps.frame_crop_bottom_offset = (whole.1 - size.1) / 2;
        }
        sps.pSequenceParameterSetVui = &vui;

        let mut pps: StdVideoH264PictureParameterSet = std::mem::zeroed();
        pps.flags.set_entropy_coding_mode_flag(!plain as u32);
        pps.flags.set_deblocking_filter_control_present_flag(1);
        pps.weighted_bipred_idc = StdVideoH264WeightedBipredIdc_STD_VIDEO_H264_WEIGHTED_BIPRED_IDC_DEFAULT;

        let add = vk::VideoEncodeH264SessionParametersAddInfoKHR::default().std_sp_ss(std::slice::from_ref(&sps)).std_pp_ss(std::slice::from_ref(&pps));
        let mut h264 = vk::VideoEncodeH264SessionParametersCreateInfoKHR::default().max_std_sps_count(1).max_std_pps_count(1).parameters_add_info(&add);
        let info = vk::VideoSessionParametersCreateInfoKHR::default().video_session(self.session).push_next(&mut h264);
        let device = chip.device.handle();
        (chip.video.fp().create_video_session_parameters_khr)(device, &info, std::ptr::null(), &mut self.parameters).result().map_err(vk_err("parameters"))?;

        // the driver may have changed something, so it says itself what a reader needs
        let mut which = vk::VideoEncodeH264SessionParametersGetInfoKHR::default().write_std_sps(true).write_std_pps(true);
        let get = vk::VideoEncodeSessionParametersGetInfoKHR::default().video_session_parameters(self.parameters).push_next(&mut which);
        let read = chip.encode.fp().get_encoded_video_session_parameters_khr;
        let mut len = 0;
        read(device, &get, std::ptr::null_mut(), &mut len, std::ptr::null_mut()).result().map_err(vk_err("header"))?;
        self.header = vec![0; len];
        read(device, &get, std::ptr::null_mut(), &mut len, self.header.as_mut_ptr() as *mut c_void).result().map_err(vk_err("header"))?;
        self.header.truncate(len);
        if h264::has_header(&self.header) {
            Ok(())
        } else {
            Err("the driver gives no header".into())
        }
    }

    unsafe fn open_pictures(&mut self, whole: (u32, u32)) -> Result<(), Fail> {
        let chip = self.chip.clone();
        let device = &chip.device;
        let families = [chip.family, chip.copies.unwrap_or(chip.family)];
        let mut image = |format, usage, layers, shared: bool| -> Result<vk::Image, Fail> {
            let mut list = vk::VideoProfileListInfoKHR::default().profiles(std::slice::from_ref(&chip.profile.info));
            let mut info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(vk::Extent3D { width: whole.0, height: whole.1, depth: 1 })
                .mip_levels(1)
                .array_layers(layers)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(usage)
                .push_next(&mut list);
            if shared && chip.copies.is_some() {
                info = info.sharing_mode(vk::SharingMode::CONCURRENT).queue_family_indices(&families);
            }
            let image = device.create_image(&info, None).map_err(vk_err("picture"))?;
            let memory = chip.memory(device.get_image_memory_requirements(image), vk::MemoryPropertyFlags::DEVICE_LOCAL, vk::MemoryPropertyFlags::empty());
            let bound = memory.and_then(|m| {
                self.memories.push(m);
                device.bind_image_memory(image, m, 0).map_err(vk_err("picture memory"))
            });
            if let Err(e) = bound {
                device.destroy_image(image, None);
                return Err(e);
            }
            Ok(image)
        };
        let input = image(INPUT, vk::ImageUsageFlags::VIDEO_ENCODE_SRC_KHR | vk::ImageUsageFlags::TRANSFER_DST, 1, true)?;
        let kept = image(chip.limits.dpb, vk::ImageUsageFlags::VIDEO_ENCODE_DPB_KHR, 2, false);
        self.input = input;
        self.kept = kept?;
        let view = |image, format, usage, layer| {
            let mut only = vk::ImageViewUsageCreateInfo::default().usage(usage);
            let info = vk::ImageViewCreateInfo::default()
                .image(image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(vk::ImageSubresourceRange { aspect_mask: COLOR, level_count: 1, base_array_layer: layer, layer_count: 1, ..Default::default() })
                .push_next(&mut only);
            device.create_image_view(&info, None).map_err(vk_err("picture view"))
        };
        self.input_view = view(self.input, INPUT, vk::ImageUsageFlags::VIDEO_ENCODE_SRC_KHR, 0)?;
        for layer in 0..2 {
            self.kept_views[layer] = view(self.kept, chip.limits.dpb, vk::ImageUsageFlags::VIDEO_ENCODE_DPB_KHR, layer as u32)?;
        }

        let raw = whole.0 as u64 * whole.1 as u64 * 3 / 2;
        self.way = device.create_buffer(&vk::BufferCreateInfo::default().size(raw).usage(vk::BufferUsageFlags::TRANSFER_SRC), None).map_err(vk_err("buffer"))?;
        self.way_at = self.reach(self.way, vk::MemoryPropertyFlags::empty())?;
        let limits = chip.limits;
        self.bits_size = (raw + 65536).next_multiple_of(limits.size.max(limits.offset).max(1));
        let mut list = vk::VideoProfileListInfoKHR::default().profiles(std::slice::from_ref(&chip.profile.info));
        let info = vk::BufferCreateInfo::default().size(self.bits_size).usage(vk::BufferUsageFlags::VIDEO_ENCODE_DST_KHR).push_next(&mut list);
        self.bits = device.create_buffer(&info, None).map_err(vk_err("buffer"))?;
        self.bits_at = self.reach(self.bits, vk::MemoryPropertyFlags::HOST_CACHED)?;
        Ok(())
    }

    /// Memory for a buffer that the processor writes or reads.
    unsafe fn reach(&mut self, buffer: vk::Buffer, wish: vk::MemoryPropertyFlags) -> Result<*mut u8, Fail> {
        let device = &self.chip.device;
        let memory = self.chip.memory(device.get_buffer_memory_requirements(buffer), wish, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT)?;
        self.memories.push(memory);
        device.bind_buffer_memory(buffer, memory, 0).map_err(vk_err("buffer memory"))?;
        device.map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty()).map(|at| at as *mut u8).map_err(vk_err("buffer memory"))
    }

    unsafe fn open_commands(&mut self) -> Result<(), Fail> {
        let chip = self.chip.clone();
        let device = &chip.device;
        for (i, family) in [Some(chip.family), chip.copies].into_iter().enumerate() {
            let Some(family) = family else { continue };
            let info = vk::CommandPoolCreateInfo::default().queue_family_index(family).flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
            self.pools[i] = device.create_command_pool(&info, None).map_err(vk_err("commands"))?;
            let info = vk::CommandBufferAllocateInfo::default().command_pool(self.pools[i]).level(vk::CommandBufferLevel::PRIMARY).command_buffer_count(1);
            self.commands[i] = device.allocate_command_buffers(&info).map_err(vk_err("commands"))?[0];
        }
        self.copied = device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None).map_err(vk_err("semaphore"))?;
        self.done = device.create_fence(&vk::FenceCreateInfo::default(), None).map_err(vk_err("fence"))?;
        let mut what = vk::QueryPoolVideoEncodeFeedbackCreateInfoKHR::default()
            .encode_feedback_flags(vk::VideoEncodeFeedbackFlagsKHR::BITSTREAM_BUFFER_OFFSET | vk::VideoEncodeFeedbackFlagsKHR::BITSTREAM_BYTES_WRITTEN);
        what.p_next = &chip.profile.info as *const _ as *const c_void;
        let mut info = vk::QueryPoolCreateInfo::default().query_type(vk::QueryType::VIDEO_ENCODE_FEEDBACK_KHR).query_count(1);
        info.p_next = &what as *const _ as *const c_void;
        self.queries = device.create_query_pool(&info, None).map_err(vk_err("query"))?;
        Ok(())
    }

    /// The picture where the chip can fetch it, its last lines and columns repeated up to whole blocks.
    unsafe fn fill(&self, picture: &Planes) {
        let ((w, h), (ww, wh)) = (self.size, self.whole);
        let to = std::slice::from_raw_parts_mut(self.way_at, ww * wh * 3 / 2);
        let (bright, colours) = to.split_at_mut(ww * wh);
        for (y, line) in bright.chunks_exact_mut(ww).enumerate() {
            let from = &picture.y.0[y.min(h - 1) * picture.y.1..][..w];
            line[..w].copy_from_slice(from);
            line[w..].fill(from[w - 1]);
        }
        for (y, line) in colours.chunks_exact_mut(ww).enumerate() {
            let y = y.min(h / 2 - 1);
            let (u, v) = (&picture.u.0[y * picture.u.1..][..w / 2], &picture.v.0[y * picture.v.1..][..w / 2]);
            for ((to, u), v) in line.chunks_exact_mut(2).zip(u).zip(v) {
                (to[0], to[1]) = (*u, *v);
            }
            for to in line[w..].chunks_exact_mut(2) {
                (to[0], to[1]) = (u[w / 2 - 1], v[w / 2 - 1]);
            }
        }
    }

    unsafe fn copy(&self, commands: vk::CommandBuffer) {
        let device = &self.chip.device;
        let (w, h) = (self.whole.0 as u32, self.whole.1 as u32);
        let to_copy = barrier(self.input, 1)
            .src_stage_mask(vk::PipelineStageFlags2::NONE)
            .dst_stage_mask(vk::PipelineStageFlags2::COPY)
            .dst_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL);
        device.cmd_pipeline_barrier2(commands, &vk::DependencyInfo::default().image_memory_barriers(&[to_copy]));
        let plane = |aspect, offset, w, h| {
            vk::BufferImageCopy::default()
                .buffer_offset(offset)
                .image_subresource(vk::ImageSubresourceLayers { aspect_mask: aspect, layer_count: 1, ..Default::default() })
                .image_extent(vk::Extent3D { width: w, height: h, depth: 1 })
        };
        let planes = [plane(vk::ImageAspectFlags::PLANE_0, 0, w, h), plane(vk::ImageAspectFlags::PLANE_1, w as u64 * h as u64, w / 2, h / 2)];
        device.cmd_copy_buffer_to_image(commands, self.way, self.input, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &planes);
    }

    unsafe fn one(&mut self, picture: &Planes, time: i64, key: bool) -> Result<(), Fail> {
        self.fill(picture);
        let chip = self.chip.clone();
        let device = &chip.device;
        let fresh = self.pace.is_none();
        let key = key || fresh;
        let since = if key { 0 } else { self.since_key + 1 };
        let next = 1 - self.last;
        let once = vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);

        let [commands, copy] = self.commands;
        if chip.copies.is_some() {
            device.begin_command_buffer(copy, &once).map_err(vk_err("commands"))?;
            self.copy(copy);
            device.end_command_buffer(copy).map_err(vk_err("commands"))?;
        }
        device.begin_command_buffer(commands, &once).map_err(vk_err("commands"))?;
        if chip.copies.is_none() {
            self.copy(commands);
        }
        let encodes = vk::PipelineStageFlags2::VIDEO_ENCODE_KHR;
        let (reads, writes) = (vk::AccessFlags2::VIDEO_ENCODE_READ_KHR, vk::AccessFlags2::VIDEO_ENCODE_WRITE_KHR);
        // on a chip that copies elsewhere the semaphore stands for the copy
        let (after, wrote) = if chip.copies.is_none() { (vk::PipelineStageFlags2::COPY, vk::AccessFlags2::TRANSFER_WRITE) } else { (encodes, vk::AccessFlags2::NONE) };
        let mut ready = vec![barrier(self.input, 1)
            .src_stage_mask(after)
            .src_access_mask(wrote)
            .dst_stage_mask(encodes)
            .dst_access_mask(reads)
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::VIDEO_ENCODE_SRC_KHR)];
        if fresh {
            ready.push(barrier(self.kept, 2).src_stage_mask(vk::PipelineStageFlags2::NONE).dst_stage_mask(encodes).dst_access_mask(reads | writes).new_layout(vk::ImageLayout::VIDEO_ENCODE_DPB_KHR));
        }
        let before = [vk::MemoryBarrier2::default().src_stage_mask(encodes).src_access_mask(writes).dst_stage_mask(encodes).dst_access_mask(reads | writes)];
        device.cmd_pipeline_barrier2(commands, &vk::DependencyInfo::default().memory_barriers(&before).image_memory_barriers(&ready));
        device.cmd_reset_query_pool(commands, self.queries, 0, 1);

        let extent = vk::Extent2D { width: self.whole.0 as u32, height: self.whole.1 as u32 };
        let resource = |view| vk::VideoPictureResourceInfoKHR::default().coded_extent(extent).image_view_binding(view);
        let (new_at, old_at) = (resource(self.kept_views[next]), resource(self.kept_views[self.last]));
        let about = |since: u32| {
            let mut info: StdVideoEncodeH264ReferenceInfo = std::mem::zeroed();
            info.primary_pic_type = if since == 0 { StdVideoH264PictureType_STD_VIDEO_H264_PICTURE_TYPE_IDR } else { StdVideoH264PictureType_STD_VIDEO_H264_PICTURE_TYPE_P };
            info.FrameNum = since % ROUND;
            info.PicOrderCnt = since as i32 * 2;
            info
        };
        let (new_about, old_about) = (about(since), about(since.saturating_sub(1)));
        let mut new_h264 = vk::VideoEncodeH264DpbSlotInfoKHR::default().std_reference_info(&new_about);
        let mut old_h264 = vk::VideoEncodeH264DpbSlotInfoKHR::default().std_reference_info(&old_about);
        let new_slot = vk::VideoReferenceSlotInfoKHR::default().slot_index(next as i32).picture_resource(&new_at).push_next(&mut new_h264);
        let old_slot = [vk::VideoReferenceSlotInfoKHR::default().slot_index(self.last as i32).picture_resource(&old_at).push_next(&mut old_h264)];
        let old_slot = if key { &[][..] } else { &old_slot[..] };

        // at the start the new picture has no place yet, which -1 says
        let mut bound = new_slot;
        bound.slot_index = -1;
        let mut slots = vec![bound];
        slots.extend_from_slice(old_slot);

        let wanted = self.wanted;
        let mode = chip.limits.mode;
        // empty, but without them NVIDIA's driver refuses the picture
        let mut plain = [vk::VideoEncodeH264RateControlLayerInfoKHR::default(); 2];
        let [now_plain, new_plain] = &mut plain;
        let limits = |pace: Pace| {
            vk::VideoEncodeRateControlLayerInfoKHR::default().average_bitrate(pace.bitrate).max_bitrate(pace.bitrate).frame_rate_numerator(pace.fps).frame_rate_denominator(1)
        };
        let now_layer = [limits(self.pace.unwrap_or(wanted)).push_next(now_plain)];
        let new_layer = [limits(wanted).push_next(new_plain)];
        // key pictures come only when someone asks
        let gop = || {
            vk::VideoEncodeH264RateControlInfoKHR::default()
                .flags(vk::VideoEncodeH264RateControlFlagsKHR::REGULAR_GOP | vk::VideoEncodeH264RateControlFlagsKHR::REFERENCE_PATTERN_FLAT)
                .gop_frame_count(u32::MAX)
                .idr_period(u32::MAX)
                .temporal_layer_count(1)
        };
        let control = |layers| {
            vk::VideoEncodeRateControlInfoKHR::default().rate_control_mode(mode).layers(layers).virtual_buffer_size_in_ms(500).initial_virtual_buffer_size_in_ms(250)
        };
        let (mut now_gop, mut new_gop) = (gop(), gop());
        let (mut now, mut new) = (control(&now_layer), control(&new_layer));
        let mut begin = vk::VideoBeginCodingInfoKHR::default().video_session(self.session).video_session_parameters(self.parameters).reference_slots(&slots);
        if !fresh {
            begin = begin.push_next(&mut now).push_next(&mut now_gop);
        }
        (chip.video.fp().cmd_begin_video_coding_khr)(commands, &begin);
        if self.pace != Some(wanted) {
            let what = if fresh { vk::VideoCodingControlFlagsKHR::RESET } else { vk::VideoCodingControlFlagsKHR::empty() };
            let change = vk::VideoCodingControlInfoKHR::default().flags(what | vk::VideoCodingControlFlagsKHR::ENCODE_RATE_CONTROL).push_next(&mut new).push_next(&mut new_gop);
            (chip.video.fp().cmd_control_video_coding_khr)(commands, &change);
        }

        let mut lists: StdVideoEncodeH264ReferenceListsInfo = std::mem::zeroed();
        lists.RefPicList0 = [NOTHING; 32];
        lists.RefPicList1 = [NOTHING; 32];
        if !key {
            lists.RefPicList0[0] = self.last as u8;
        }
        let mut std: StdVideoEncodeH264PictureInfo = std::mem::zeroed();
        std.flags.set_IdrPicFlag(key as u32);
        std.flags.set_is_reference(1);
        std.idr_pic_id = self.keys % 2;
        std.primary_pic_type = new_about.primary_pic_type;
        std.frame_num = new_about.FrameNum;
        std.PicOrderCnt = new_about.PicOrderCnt;
        std.pRefLists = &lists;
        let mut slice: StdVideoEncodeH264SliceHeader = std::mem::zeroed();
        slice.slice_type = if key { StdVideoH264SliceType_STD_VIDEO_H264_SLICE_TYPE_I } else { StdVideoH264SliceType_STD_VIDEO_H264_SLICE_TYPE_P };
        let slices = [vk::VideoEncodeH264NaluSliceInfoKHR::default().std_slice_header(&slice)];
        let mut h264 = vk::VideoEncodeH264PictureInfoKHR::default().nalu_slice_entries(&slices).std_picture_info(&std);
        let info = vk::VideoEncodeInfoKHR::default()
            .dst_buffer(self.bits)
            .dst_buffer_range(self.bits_size)
            .src_picture_resource(resource(self.input_view))
            .setup_reference_slot(&new_slot)
            .reference_slots(old_slot)
            .push_next(&mut h264);
        device.cmd_begin_query(commands, self.queries, 0, vk::QueryControlFlags::empty());
        (chip.encode.fp().cmd_encode_video_khr)(commands, &info);
        device.cmd_end_query(commands, self.queries, 0);
        (chip.video.fp().cmd_end_video_coding_khr)(commands, &vk::VideoEndCodingInfoKHR::default());
        let read = [vk::MemoryBarrier2::default()
            .src_stage_mask(encodes)
            .src_access_mask(writes)
            .dst_stage_mask(vk::PipelineStageFlags2::HOST)
            .dst_access_mask(vk::AccessFlags2::HOST_READ)];
        device.cmd_pipeline_barrier2(commands, &vk::DependencyInfo::default().memory_barriers(&read));
        device.end_command_buffer(commands).map_err(vk_err("commands"))?;

        device.reset_fences(&[self.done]).map_err(vk_err("fence"))?;
        {
            let queues = chip.queues.lock();
            let (copied, wait) = ([self.copied], [vk::PipelineStageFlags::ALL_COMMANDS]);
            let (first, main) = ([copy], [commands]);
            let mut submit = vk::SubmitInfo::default().command_buffers(&main);
            if let Some(queue) = queues.1 {
                device.queue_submit(queue, &[vk::SubmitInfo::default().command_buffers(&first).signal_semaphores(&copied)], vk::Fence::null()).map_err(vk_err("copy"))?;
                submit = submit.wait_semaphores(&copied).wait_dst_stage_mask(&wait);
            }
            // from here until the fence says so the driver uses all of it
            self.hangs = true;
            device.queue_submit(queues.0, &[submit], self.done).map_err(vk_err("compress"))?;
        }
        device.wait_for_fences(&[self.done], true, PICTURE_IN).map_err(vk_err("the picture doesn't come back"))?;
        self.hangs = false;

        let mut came = [[0u32; 3]];
        if chip.says_failed {
            device.get_query_pool_results(self.queries, 0, &mut came, vk::QueryResultFlags::WITH_STATUS_KHR).map_err(vk_err("result"))?;
        } else {
            let mut two = [[0u32; 2]];
            device.get_query_pool_results(self.queries, 0, &mut two, vk::QueryResultFlags::empty()).map_err(vk_err("result"))?;
            came = [[two[0][0], two[0][1], 1]];
        }
        let [at, len, status] = came[0];
        if status as i32 <= 0 || len == 0 || at as u64 + len as u64 > self.bits_size {
            return Err(format!("the picture failed ({})", status as i32));
        }
        let made = std::slice::from_raw_parts(self.bits_at.add(at as usize), len as usize);
        let whole = if key { [&self.header[..], made].concat() } else { made.to_vec() };
        self.pace = Some(wanted);
        (self.since_key, self.last) = (since, next);
        self.keys = self.keys.wrapping_add(key as u16);
        (self.out)(&h264::tidy(&whole), time, key);
        Ok(())
    }
}

/// All of a picture, whose contents so far may go unless the old layout is set.
fn barrier(image: vk::Image, layers: u32) -> vk::ImageMemoryBarrier2<'static> {
    vk::ImageMemoryBarrier2::default()
        .image(image)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .subresource_range(vk::ImageSubresourceRange { aspect_mask: COLOR, level_count: 1, layer_count: layers, ..Default::default() })
}

impl Encode for Encoder {
    fn encode(&mut self, picture: &Planes, time: i64, key: bool) -> Took {
        if self.hangs {
            return Took::Broken;
        }
        // SAFETY: the pictures have the size it was opened with, and nothing is touched while the driver works.
        match unsafe { self.one(picture, time, key) } {
            Ok(()) => Took::Yes,
            Err(e) => {
                log::warn!("video: Vulkan takes no more pictures ({e})");
                Took::Broken
            }
        }
    }

    fn rate(&mut self, bitrate: u32) {
        self.wanted.bitrate = (bitrate as u64).clamp(30_000, self.chip.limits.bitrate.max(30_000));
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if self.hangs {
            // the driver may still be at it: the chip stays open, and the memory with it
            std::mem::forget(self.chip.clone());
            return;
        }
        let (chip, device) = (&self.chip, &self.chip.device);
        // SAFETY: the driver is done with all of it. Nothing happens for what was never made.
        unsafe {
            device.destroy_query_pool(self.queries, None);
            device.destroy_fence(self.done, None);
            device.destroy_semaphore(self.copied, None);
            for pool in self.pools {
                device.destroy_command_pool(pool, None);
            }
            for view in self.kept_views.into_iter().chain([self.input_view]) {
                device.destroy_image_view(view, None);
            }
            for image in [self.input, self.kept] {
                device.destroy_image(image, None);
            }
            for buffer in [self.way, self.bits] {
                device.destroy_buffer(buffer, None);
            }
            let video = chip.video.fp();
            (video.destroy_video_session_parameters_khr)(device.handle(), self.parameters, std::ptr::null());
            (video.destroy_video_session_khr)(device.handle(), self.session, std::ptr::null());
            for memory in self.memories.drain(..) {
                device.free_memory(memory, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_fit_size_and_speed() {
        let of = |w: u32, h: u32, fps| level(w.div_ceil(16) * h.div_ceil(16), fps);
        assert_eq!(of(1280, 720, 30), StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_3_1);
        assert_eq!(of(1920, 1080, 30), StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_4_1);
        assert_eq!(of(1920, 1080, 60), StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_4_2);
        assert_eq!(of(3840, 2160, 60), StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_5_2);
        assert_eq!(of(7680, 4320, 60), StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_5_2);
    }

    #[test]
    fn sizes_become_whole_blocks() {
        assert_eq!((blocks(1080, 1), blocks(1366, 16), blocks(720, 32), blocks(640, 0)), (1088, 1376, 736, 640));
    }
}
