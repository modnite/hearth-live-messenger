//! Finds the person in a camera picture, on the processor alone. A small reader and runner for one
//! network (res/person.bin, see res/README.md), so no TensorFlow library has to ship with the app.

/// What the network looks at, and the size of the mask it gives back.
pub const W: usize = 256;
pub const H: usize = 144;

const CONV: u32 = 0;
const DEPTHWISE: u32 = 1;
const UPSCALE2: u32 = 2;
const RELU: u32 = 3;
const HARD_SWISH: u32 = 4;
const SIGMOID: u32 = 5;
const MEAN: u32 = 6;
const ADD: u32 = 7;
const MUL: u32 = 8;
const RESIZE: u32 = 9;

/// Output channels are worked out this many at a time.
const LANES: usize = 16;

struct Op {
    kind: u32,
    stride: usize,
    a: usize,
    b: usize,
    out: usize,
    h: usize,
    w: usize,
    c: usize,
    kh: usize,
    kw: usize,
    ic: usize,
    /// Conv: [block of LANES outputs][kernel spot][input channel][lane]. Others: as in the file.
    weights: Vec<f32>,
    bias: Vec<f32>,
}

#[derive(Default, Clone)]
struct Tensor {
    h: usize,
    w: usize,
    c: usize,
    v: Vec<f32>,
}

pub struct PersonFinder {
    ops: Vec<Op>,
    tensors: Vec<Tensor>,
}

fn half(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0f32 } else { 1.0 };
    let e = (h >> 10) & 31;
    let m = (h & 1023) as f32;
    sign * if e == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(e as i32 - 15) }
}

impl PersonFinder {
    pub fn new() -> Self {
        let file: &[u8] = include_bytes!("../res/person.bin");
        let word = |i: usize| u32::from_le_bytes(file[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(&file[..4], b"HPM1");
        let (tensors, count) = (word(4), word(8));
        let floats: Vec<f32> = file[12 + count * 56..].chunks_exact(2).map(|b| half(u16::from_le_bytes([b[0], b[1]]))).collect();
        let ops = (0..count)
            .map(|i| {
                let f = |k: usize| word(12 + i * 56 + k * 4);
                let (kind, c, kh, kw, ic, at) = (f(0) as u32, f(7), f(8), f(9), f(10), f(11));
                let weights = match kind {
                    CONV => {
                        let n = kh * kw * ic;
                        let mut v = vec![0.0; c.div_ceil(LANES) * n * LANES];
                        for o in 0..c {
                            for k in 0..n {
                                v[(o / LANES * n + k) * LANES + o % LANES] = floats[at + o * n + k];
                            }
                        }
                        v
                    }
                    DEPTHWISE | UPSCALE2 => floats[at..at + kh * kw * ic].to_vec(),
                    _ => Vec::new(),
                };
                let bias = floats[f(12)..f(12) + f(13)].to_vec();
                Op { kind, stride: f(1), a: f(2), b: f(3), out: f(4), h: f(5), w: f(6), c, kh, kw, ic, weights, bias }
            })
            .collect::<Vec<_>>();
        let mut all = vec![Tensor::default(); tensors];
        all[0] = Tensor { h: H, w: W, c: 3, v: vec![0.0; W * H * 3] };
        for op in &ops {
            all[op.out] = Tensor { h: op.h, w: op.w, c: op.c, v: vec![0.0; op.h * op.w * op.c] };
        }
        PersonFinder { ops, tensors: all }
    }

    /// The picture to look at: H rows of W pixels, R G B from 0 to 1.
    pub fn input(&mut self) -> &mut [f32] {
        &mut self.tensors[0].v
    }

    /// How sure it is that each spot is a person, 0 to 1.
    pub fn run(&mut self) -> &[f32] {
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma") {
            // SAFETY: just checked that this processor has both.
            unsafe { self.run_avx2() };
            return &self.tensors[self.ops.last().unwrap().out].v;
        }
        self.run_ops::<false>();
        &self.tensors[self.ops.last().unwrap().out].v
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2,fma")]
    unsafe fn run_avx2(&mut self) {
        self.run_ops::<true>();
    }

    #[inline(always)]
    fn run_ops<const FMA: bool>(&mut self) {
        for op in &self.ops {
            let mut out = std::mem::take(&mut self.tensors[op.out]);
            let a = &self.tensors[op.a];
            match op.kind {
                CONV if op.kh == 1 && op.stride == 1 => pointwise::<FMA>(op, &a.v, &mut out.v),
                CONV => conv::<FMA>(op, a, &mut out.v),
                DEPTHWISE => depthwise::<FMA>(op, a, &mut out.v),
                UPSCALE2 => upscale2(op, a, &mut out.v),
                RELU => each(&a.v, &mut out.v, |x| x.max(0.0)),
                HARD_SWISH => each(&a.v, &mut out.v, |x| x * (x + 3.0).max(0.0).min(6.0) * (1.0 / 6.0)),
                SIGMOID => each(&a.v, &mut out.v, |x| 1.0 / (1.0 + (-x).exp())),
                MEAN => {
                    out.v.fill(0.0);
                    for px in a.v.chunks_exact(op.c) {
                        out.v.iter_mut().zip(px).for_each(|(o, x)| *o += x);
                    }
                    let n = 1.0 / (a.h * a.w) as f32;
                    out.v.iter_mut().for_each(|o| *o *= n);
                }
                ADD => {
                    let b = &self.tensors[op.b];
                    out.v.iter_mut().zip(&a.v).zip(&b.v).for_each(|((o, x), y)| *o = x + y);
                }
                // always a picture times one number per channel
                MUL => {
                    let b = &self.tensors[op.b].v;
                    for (o, x) in out.v.chunks_exact_mut(op.c).zip(a.v.chunks_exact(op.c)) {
                        o.iter_mut().zip(x).zip(b).for_each(|((o, x), y)| *o = x * y);
                    }
                }
                RESIZE => double(a, &mut out),
                _ => unreachable!("person.bin holds only the kinds above"),
            }
            self.tensors[op.out] = out;
        }
    }
}

#[inline(always)]
fn each(a: &[f32], out: &mut [f32], f: impl Fn(f32) -> f32) {
    out.iter_mut().zip(a).for_each(|(o, x)| *o = f(*x));
}

#[inline(always)]
fn madd<const FMA: bool>(acc: &mut [f32; LANES], x: f32, w: &[f32; LANES]) {
    for i in 0..LANES {
        acc[i] = if FMA { x.mul_add(w[i], acc[i]) } else { acc[i] + x * w[i] };
    }
}

/// 1x1 convolution, four pixels at a time.
#[inline(always)]
fn pointwise<const FMA: bool>(op: &Op, a: &[f32], out: &mut [f32]) {
    const PX: usize = 4;
    let (ic, oc) = (op.ic, op.c);
    for (px, o) in a.chunks(ic * PX).zip(out.chunks_mut(oc * PX)) {
        let n = px.len() / ic;
        for (block, w) in op.weights.chunks_exact(ic * LANES).enumerate() {
            let first = block * LANES;
            let lanes = LANES.min(oc - first);
            let mut acc = [[0f32; LANES]; PX];
            for p in acc.iter_mut() {
                p[..lanes].copy_from_slice(&op.bias[first..first + lanes]);
            }
            if n == PX {
                let (p0, rest) = px.split_at(ic);
                let (p1, rest) = rest.split_at(ic);
                let (p2, p3) = rest.split_at(ic);
                let [a0, a1, a2, a3] = &mut acc;
                for ((((w, x0), x1), x2), x3) in w.chunks_exact(LANES).zip(p0).zip(p1).zip(p2).zip(p3) {
                    let w: &[f32; LANES] = w.try_into().unwrap();
                    madd::<FMA>(a0, *x0, w);
                    madd::<FMA>(a1, *x1, w);
                    madd::<FMA>(a2, *x2, w);
                    madd::<FMA>(a3, *x3, w);
                }
            } else {
                for (p, acc) in px.chunks_exact(ic).zip(acc.iter_mut()) {
                    for (w, x) in w.chunks_exact(LANES).zip(p) {
                        madd::<FMA>(acc, *x, w.try_into().unwrap());
                    }
                }
            }
            for (o, acc) in o.chunks_exact_mut(oc).zip(&acc) {
                o[first..first + lanes].copy_from_slice(&acc[..lanes]);
            }
        }
    }
}

/// Where the kernel starts so the picture keeps its size (TensorFlow's "same" padding).
fn pad(inp: usize, out: usize, k: usize, stride: usize) -> isize {
    ((out as isize - 1) * stride as isize + k as isize - inp as isize).max(0) / 2
}

#[inline(always)]
fn conv<const FMA: bool>(op: &Op, a: &Tensor, out: &mut [f32]) {
    let (pt, pl) = (pad(a.h, op.h, op.kh, op.stride), pad(a.w, op.w, op.kw, op.stride));
    for y in 0..op.h {
        for x in 0..op.w {
            let o = &mut out[(y * op.w + x) * op.c..][..op.c];
            for (block, w) in op.weights.chunks_exact(op.kh * op.kw * op.ic * LANES).enumerate() {
                let first = block * LANES;
                let lanes = LANES.min(op.c - first);
                let mut acc = [0f32; LANES];
                acc[..lanes].copy_from_slice(&op.bias[first..first + lanes]);
                for ky in 0..op.kh {
                    for kx in 0..op.kw {
                        let (iy, ix) = ((y * op.stride + ky) as isize - pt, (x * op.stride + kx) as isize - pl);
                        if iy < 0 || ix < 0 || iy >= a.h as isize || ix >= a.w as isize {
                            continue;
                        }
                        let px = &a.v[(iy as usize * a.w + ix as usize) * op.ic..][..op.ic];
                        let w = &w[(ky * op.kw + kx) * op.ic * LANES..];
                        for (x, w) in px.iter().zip(w.chunks_exact(LANES)) {
                            madd::<FMA>(&mut acc, *x, w.try_into().unwrap());
                        }
                    }
                }
                o[first..first + lanes].copy_from_slice(&acc[..lanes]);
            }
        }
    }
}

/// Each channel on its own.
#[inline(always)]
fn depthwise<const FMA: bool>(op: &Op, a: &Tensor, out: &mut [f32]) {
    let c = op.c;
    let (pt, pl) = (pad(a.h, op.h, op.kh, op.stride), pad(a.w, op.w, op.kw, op.stride));
    for y in 0..op.h {
        for x in 0..op.w {
            let o = &mut out[(y * op.w + x) * c..][..c];
            o.copy_from_slice(&op.bias);
            for ky in 0..op.kh {
                let iy = (y * op.stride + ky) as isize - pt;
                if iy < 0 || iy >= a.h as isize {
                    continue;
                }
                for kx in 0..op.kw {
                    let ix = (x * op.stride + kx) as isize - pl;
                    if ix < 0 || ix >= a.w as isize {
                        continue;
                    }
                    let px = &a.v[(iy as usize * a.w + ix as usize) * c..][..c];
                    let w = &op.weights[(ky * op.kw + kx) * c..][..c];
                    for ((o, x), w) in o.iter_mut().zip(px).zip(w) {
                        *o = if FMA { x.mul_add(*w, *o) } else { *o + x * w };
                    }
                }
            }
        }
    }
}

/// The last step: every spot becomes a 2x2 square of the mask.
#[inline(always)]
fn upscale2(op: &Op, a: &Tensor, out: &mut [f32]) {
    for (i, px) in a.v.chunks_exact(op.ic).enumerate() {
        let (y, x) = (i / a.w * 2, i % a.w * 2);
        for k in 0..4 {
            let w = &op.weights[k * op.ic..][..op.ic];
            out[(y + k / 2) * op.w + x + k % 2] = op.bias[0] + px.iter().zip(w).map(|(x, w)| x * w).sum::<f32>();
        }
    }
}

/// Twice the size, smoothly.
#[inline(always)]
fn double(a: &Tensor, out: &mut Tensor) {
    let c = a.c;
    let spot = |i: usize, n: usize| {
        let at = (i as f32 + 0.5) * 0.5 - 0.5;
        let low = at.floor();
        let clamp = |v: f32| (v.max(0.0) as usize).min(n - 1);
        (clamp(low), clamp(low + 1.0), at - low)
    };
    for y in 0..out.h {
        let (y0, y1, fy) = spot(y, a.h);
        for x in 0..out.w {
            let (x0, x1, fx) = spot(x, a.w);
            let at = |y: usize, x: usize| &a.v[(y * a.w + x) * c..][..c];
            let (p, q, r, s) = (at(y0, x0), at(y0, x1), at(y1, x0), at(y1, x1));
            let o = &mut out.v[(y * out.w + x) * c..][..c];
            for i in 0..c {
                let top = p[i] + (q[i] - p[i]) * fx;
                let low = r[i] + (s[i] - r[i]) * fx;
                o[i] = top + (low - top) * fy;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A round head over a body on a stripy wall. The expected numbers are what Google's own
    /// runner (LiteRT) gives for the original model file.
    pub(crate) fn drawing(v: &mut [f32]) {
        for (i, px) in v.chunks_exact_mut(3).enumerate() {
            let (x, y) = ((i % W) as f32, (i / W) as f32);
            let person = (x - 128.0).powi(2) + (y - 55.0).powi(2) < 784.0 || ((x - 128.0) / 60.0).powi(2) + ((y - 150.0) / 62.0).powi(2) < 1.0;
            for (c, p) in px.iter_mut().enumerate() {
                *p = if person { [200.0, 150.0, 120.0][c] } else { ((i % W * 3 + i / W * 5 + c * 40) % 160) as f32 } / 255.0;
            }
        }
    }

    #[test]
    fn same_answer_as_googles_runner() {
        let mut f = PersonFinder::new();
        drawing(f.input());
        let check = |m: &[f32]| {
            for (y, x, want) in [(10, 10, 0.0), (55, 128, 1.0), (100, 128, 0.3622), (120, 60, 0.0), (30, 128, 0.9612)] {
                let got = m[y * W + x];
                assert!((got - want).abs() < 0.01, "at {x},{y}: {got}, expected {want}");
            }
            let mean = m.iter().sum::<f32>() / m.len() as f32;
            assert!((mean - 0.12088).abs() < 0.0005, "mean {mean}");
        };
        check(f.run());
        // and without the fast instructions, for older processors
        f.run_ops::<false>();
        check(&f.tensors[f.ops.last().unwrap().out].v);
    }
}
