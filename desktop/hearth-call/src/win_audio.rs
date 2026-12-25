//! The microphones and speakers Windows has right now, with what cpal does not tell: which belong to one
//! headset, and which are Bluetooth. The names are the ones cpal finds them by.

use windows::core::{BSTR, GUID};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{eCapture, eConsole, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED, STGM_READ};
use windows::Win32::System::Variant::VT_CLSID;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

use crate::route::Device;

const DEVICE: GUID = GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0);
const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: DEVICE, pid: 14 };
/// Which part of Windows found it: BTHENUM, BTHHFENUM, BTHLE..., USB, HDAUDIO.
const ENUMERATOR: PROPERTYKEY = PROPERTYKEY { fmtid: DEVICE, pid: 24 };
const FORM: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e), pid: 0 };
/// The same for everything in one physical device.
const CONTAINER: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c), pid: 2 };

const HEADPHONES: u32 = 3;
const HEADSET: u32 = 5;

/// What is connected, and the names of the system's defaults.
#[derive(Default)]
pub struct Now {
    pub mics: Vec<Device>,
    pub speakers: Vec<Device>,
    pub mic: Option<String>,
    pub speaker: Option<String>,
}

/// None when Windows would not say.
pub fn now() -> Option<Now> {
    unsafe {
        // An error only means this thread already uses COM another way, which does as well.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let list = |flow| -> Option<Vec<Device>> {
            let found = all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE).ok()?;
            Some((0..found.GetCount().ok()?).filter_map(|i| describe(&found.Item(i).ok()?)).collect())
        };
        let default = |flow| all.GetDefaultAudioEndpoint(flow, eConsole).ok().and_then(|d| describe(&d)).map(|d| d.id);
        Some(Now { mics: list(eCapture)?, speakers: list(eRender)?, mic: default(eCapture), speaker: default(eRender) })
    }
}

unsafe fn describe(d: &IMMDevice) -> Option<Device> {
    let props = d.OpenPropertyStore(STGM_READ).ok()?;
    let name = text(&props, &NAME)?;
    let bluetooth = text(&props, &ENUMERATOR).is_some_and(|e| e.to_ascii_uppercase().starts_with("BTH"));
    let form = props.GetValue(&FORM).ok().and_then(|v| u32::try_from(&v).ok()).unwrap_or_default();
    let family = props.GetValue(&CONTAINER).ok().and_then(|v| guid(&v)).map_or_else(|| name.clone(), |g| format!("{g:?}"));
    Some(Device {
        id: name.clone(),
        name,
        plugged: true,
        family,
        headset: bluetooth || form == HEADPHONES || form == HEADSET,
        hands_free: bluetooth && form == HEADSET,
    })
}

unsafe fn text(props: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    let v = props.GetValue(key).ok()?;
    BSTR::try_from(&v).ok().map(|s| s.to_string()).filter(|s| !s.is_empty())
}

unsafe fn guid(v: &PROPVARIANT) -> Option<GUID> {
    let v = &v.Anonymous.Anonymous;
    (v.vt == VT_CLSID && !v.Anonymous.puuid.is_null()).then(|| *v.Anonymous.puuid)
}

#[cfg(test)]
mod tests {
    /// Prints what this computer has, and checks that cpal finds every one of them by the same name.
    #[test]
    #[ignore = "needs sound devices"]
    fn windows_devices() {
        use cpal::traits::{DeviceTrait, HostTrait};
        let started = std::time::Instant::now();
        let now = super::now().expect("the list");
        println!("took {:?}\nmicrophones {:#?}\nspeakers {:#?}\ndefaults {:?} / {:?}", started.elapsed(), now.mics, now.speakers, now.mic, now.speaker);
        let names = |d: Vec<cpal::Device>| d.iter().filter_map(|d| d.name().ok()).collect::<Vec<_>>();
        let host = cpal::default_host();
        let (inputs, outputs) = (names(host.input_devices().unwrap().collect()), names(host.output_devices().unwrap().collect()));
        println!("cpal: {inputs:?} / {outputs:?}");
        assert!(now.mics.iter().all(|d| inputs.contains(&d.id)) && now.speakers.iter().all(|d| outputs.contains(&d.id)));
        assert_eq!(now.speaker, host.default_output_device().and_then(|d| d.name().ok()));
        assert_eq!(now.mic, host.default_input_device().and_then(|d| d.name().ok()));
    }
}
