use rustfft::num_complex::Complex;
use rustfft::FftPlanner;

pub const HOP: f32 = 0.01;
pub const N_FFT: usize = 4096;
pub const E6: [f32; 7] = [35.0, 100.0, 260.0, 700.0, 1900.0, 5200.0, 14000.0];

pub fn es_bands() -> Vec<f32> {
    let k = 48usize;
    let lo = 30f32.log10();
    let hi = 16000f32.log10();
    (0..=k)
        .map(|i| 10f32.powf(lo + (hi - lo) * i as f32 / k as f32))
        .collect()
}

pub(crate) fn tilt(e: &[f32]) -> Vec<f32> {
    (0..e.len().saturating_sub(1))
        .map(|i| 3.5 * ((e[i] * e[i + 1]).sqrt() / 120.0).log2().max(0.0))
        .collect()
}

pub(crate) fn hanning(n: usize) -> Vec<f32> {
    if n <= 1 {
        return vec![1.0; n];
    }
    (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1) as f32).cos())
        .collect()
}

pub(crate) fn rfftfreq(n: usize, sr: f32) -> Vec<f32> {
    (0..=n / 2).map(|i| i as f32 * sr / n as f32).collect()
}

pub(crate) fn searchsorted(sorted: &[f32], v: f32) -> usize {
    sorted.partition_point(|&x| x < v)
}

pub(crate) fn bands(mag: &[f32], edges: &[usize]) -> Vec<f32> {
    let mut out = Vec::with_capacity(edges.len().saturating_sub(1));
    for w in edges.windows(2) {
        let a = w[0];
        let b = w[1].max(a + 1).min(mag.len());
        let a = a.min(mag.len());
        let slice = if a < b { &mag[a..b] } else { &[] };
        let sum: f32 = slice.iter().map(|x| x * x).sum();
        let cnt = slice.len().max(1);
        out.push((sum / cnt as f32).sqrt());
    }
    out
}

fn percentile(sorted_vals: &[f32], p: f32) -> f32 {
    if sorted_vals.is_empty() {
        return -30.0;
    }
    let n = sorted_vals.len();
    if n == 1 {
        return sorted_vals[0];
    }
    let rank = (p / 100.0) * (n - 1) as f32;
    let lo = rank.floor() as usize;
    let hi = (lo + 1).min(n - 1);
    let frac = rank - lo as f32;
    sorted_vals[lo] + (sorted_vals[hi] - sorted_vals[lo]) * frac
}

fn ref_level(a: &[f32]) -> f32 {
    let mut v: Vec<f32> = a.iter().copied().filter(|x| *x > -150.0).collect();
    if v.is_empty() {
        return -30.0;
    }
    v.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    percentile(&v, 98.0)
}

pub struct Analysis {
    pub db6: Vec<f32>,
    pub dbs: Vec<f32>,
    pub vo: Vec<f32>,
    pub on: Vec<f32>,
    pub ref6: f32,
    pub refs: f32,
}

pub struct Frame {
    pub b6: [f32; 6],
    pub spec: Vec<f32>,
    pub wave: [f32; 128],
}

fn at(a: &[f32], stride: usize, f: f32) -> Vec<f32> {
    if a.is_empty() || stride == 0 {
        return vec![0.0; stride];
    }
    let len = a.len() / stride;
    if len < 2 {
        return a[..stride.min(a.len())].to_vec();
    }
    let i = (f.floor().max(0.0) as usize).min(len - 2);
    let fr = (f - i as f32).clamp(0.0, 1.0);
    (0..stride)
        .map(|k| a[i * stride + k] * (1.0 - fr) + a[(i + 1) * stride + k] * fr)
        .collect()
}

fn rel(d: f32, r: f32) -> f32 {
    ((d - (r - 42.0)) / 42.0).clamp(0.0, 1.0)
}

impl Analysis {
    pub fn frame(&self, f: f32, logic: u32) -> ( [f32; 6], Vec<f32> ) {
        let d6 = at(&self.db6, 6, f);
        let ds = at(&self.dbs, 48, f);
        let prev6 = at(&self.db6, 6, (f - 3.0).max(0.0));
        let prevs = at(&self.dbs, 48, (f - 3.0).max(0.0));

        let mut b6 = [0.0f32; 6];
        if logic == 1 {
            for k in 0..6 {
                b6[k] = ((d6[k] + 60.0) / 46.0).clamp(0.0, 1.0);
            }
        } else {
            for k in 0..6 {
                let r = rel(d6[k], self.ref6);
                let p = rel(prev6[k], self.ref6);
                b6[k] = (r.powf(1.5) * 0.85 + (r - p).max(0.0) * 0.9).clamp(0.0, 1.0);
            }
        }

        let mut spec = vec![0.0f32; ds.len()];
        for k in 0..ds.len() {
            let r = rel(ds[k], self.refs);
            let p = rel(prevs[k], self.refs);
            spec[k] = (r.powf(1.5) * 0.85 + (r - p).max(0.0) * 0.9).clamp(0.0, 1.0);
        }
        (b6, spec)
    }
}

pub fn compute_analysis(buf: &[i16], n: usize, sr: u32, cancel: &dyn Fn() -> bool) -> Option<Analysis> {
    let n = n.min(buf.len() / 2);
    let hop = (sr as f32 * HOP) as usize;
    let hop = hop.max(1);
    let f_total = (n / hop + 1).max(3);
    let n_fft = N_FFT;

    let pad_front = n_fft / 2;
    // Read straight from the decoded buffer instead of materialising a padded copy.
    let mono_at = |j: usize| -> f32 {
        if j < n { (buf[j * 2] as f32 + buf[j * 2 + 1] as f32) * (0.5 / 32768.0) } else { 0.0 }
    };

    let win = hanning(n_fft);
    let fr = rfftfreq(n_fft, sr as f32);
    let es = es_bands();
    let e6_edges: Vec<usize> = E6.iter().map(|&e| searchsorted(&fr, e)).collect();
    let es_edges: Vec<usize> = es.iter().map(|&e| searchsorted(&fr, e)).collect();
    let t6 = tilt(&E6);
    let ts = tilt(&es);

    let voice_lo = searchsorted(&fr, 300.0);
    let voice_hi = searchsorted(&fr, 3400.0);

    let mut db6 = vec![0f32; f_total * 6];
    let mut dbs = vec![0f32; f_total * 48];
    let mut vo = vec![0f32; f_total];

    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n_fft);
    let mut scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
    let half = n_fft / 2 + 1;

    let mut c0 = 0usize;
    while c0 < f_total {
        if cancel() {
            return None;
        }
        let c1 = (c0 + 200).min(f_total);
        let mut frames: Vec<Vec<f32>> = vec![vec![0.0f32; half]; c1 - c0];
        for (row, fi) in (c0..c1).enumerate() {
            let start = fi * hop;
            let mut buf_c: Vec<Complex<f32>> = vec![Complex::new(0.0, 0.0); n_fft];
            for k in 0..n_fft {
                let idx = start + k;
                let s = if idx < pad_front { 0.0 } else { mono_at(idx - pad_front) };
                buf_c[k] = Complex::new(s * win[k], 0.0);
            }
            fft.process_with_scratch(&mut buf_c, &mut scratch);
            let m: Vec<f32> = buf_c[..half].iter().map(|c| c.norm() * (4.0 / n_fft as f32)).collect();
            frames[row] = m;
        }

        for (row, m) in frames.iter().enumerate() {
            let r6 = bands(m, &e6_edges);
            let rs = bands(m, &es_edges);
            let base = (c0 + row) * 6;
            for k in 0..6 {
                let v = 20.0 * (r6[k] + 1e-7).log10();
                db6[base + k] = if v < -78.0 { -200.0 } else { v + t6[k] };
            }
            let bases = (c0 + row) * 48;
            for k in 0..48 {
                let v = 20.0 * (rs[k] + 1e-7).log10();
                dbs[bases + k] = if v < -78.0 { -200.0 } else { v + ts[k] };
            }
            let lo = voice_lo.min(m.len());
            let hi = voice_hi.min(m.len()).max(lo);
            let seg = &m[lo..hi];
            let sumsq: f32 = seg.iter().map(|x| x * x).sum();
            let cnt = seg.len().max(1);
            vo[c0 + row] = 20.0 * ((sumsq / cnt as f32).sqrt() + 1e-7).log10();
        }
        c0 = c1;
    }

    let vo_s = convolve3(&vo);
    let mut on = vec![0f32; f_total];
    for i in 0..f_total {
        let prev = vo_s[(i + f_total - 3) % f_total];
        on[i] = if i < 3 { 0.0 } else { (vo_s[i] - prev).max(0.0) };
    }

    let ref6 = ref_level(&db6);
    let refs = ref_level(&dbs);

    Some(Analysis {
        db6,
        dbs,
        vo: vo_s,
        on,
        ref6,
        refs,
    })
}

fn convolve3(vo: &[f32]) -> Vec<f32> {
    let n = vo.len();
    let mut out = vec![0f32; n];
    for i in 0..n {
        let a = if i >= 1 { vo[i - 1] } else { 0.0 };
        let b = vo[i];
        let c = if i + 1 < n { vo[i + 1] } else { 0.0 };
        out[i] = (a + b + c) / 3.0;
    }
    out
}

pub struct Analyzer {
    sr: u32,
    win: Vec<f32>,
    e6_edges: Vec<usize>,
    es_edges: Vec<usize>,
    t6: Vec<f32>,
    ts: Vec<f32>,
    pub ref_level: f32,
    planner: FftPlanner<f32>,
}

impl Analyzer {
    pub fn new(sr: u32) -> Self {
        let fr = rfftfreq(N_FFT, sr as f32);
        let es = es_bands();
        Self {
            sr,
            win: hanning(N_FFT),
            e6_edges: E6.iter().map(|&e| searchsorted(&fr, e)).collect(),
            es_edges: es.iter().map(|&e| searchsorted(&fr, e)).collect(),
            t6: tilt(&E6),
            ts: tilt(&es),
            ref_level: -30.0,
            planner: FftPlanner::<f32>::new(),
        }
    }

    pub fn frame(&mut self, eng: &crate::audio::engine::Engine, logic: u32) -> Option<Frame> {
        let pos = eng.audible().max(0.0) as usize;
        let fl = eng.filled();
        if !eng.has_src() || pos < 64 || pos > fl {
            return None;
        }

        // wave
        let start = pos.saturating_sub(768);
        let mut wv: Vec<f32> = Vec::new();
        let mut i = start;
        while i < pos {
            let (l, r) = eng.sample(i);
            wv.push(((l as f32 + r as f32) * (0.5 / 32768.0) * 3.0).clamp(-1.0, 1.0));
            i += 6;
        }
        let mut wave = [0f32; 128];
        let take = wv.len().min(128);
        let off = 128 - take;
        wave[off..].copy_from_slice(&wv[wv.len() - take..]);

        if let Some(a) = eng.analysis() {
            let (b6, spec) = a.frame(pos as f32 / self.sr as f32 / HOP, logic);
            return Some(Frame { b6, spec, wave });
        }

        // realtime FFT fallback
        let n_fft = N_FFT;
        let mut seg: Vec<f32> = vec![0.0; n_fft];
        let s = pos.saturating_sub(n_fft);
        let have = (pos - s).min(n_fft);
        for k in 0..have {
            let (l, r) = eng.sample(s + k);
            seg[n_fft - have + k] = (l as f32 + r as f32) * (0.5 / 32768.0);
        }
        let mut buf_c: Vec<rustfft::num_complex::Complex<f32>> = seg
            .iter()
            .enumerate()
            .map(|(k, &v)| rustfft::num_complex::Complex::new(v * self.win[k], 0.0))
            .collect();
        let fft = self.planner.plan_fft_forward(n_fft);
        fft.process(&mut buf_c);
        let half = n_fft / 2 + 1;
        let m: Vec<f32> = buf_c[..half].iter().map(|c| c.norm() * (4.0 / n_fft as f32)).collect();
        let r6 = bands(&m, &self.e6_edges);
        let rs = bands(&m, &self.es_edges);
        let mut d6 = [0f32; 6];
        for k in 0..6 {
            let v = 20.0 * (r6[k] + 1e-7).log10();
            d6[k] = if v < -78.0 { -200.0 } else { v + self.t6[k] };
        }
        let mut ds = vec![0f32; rs.len()];
        for k in 0..rs.len() {
            let v = 20.0 * (rs[k] + 1e-7).log10();
            ds[k] = if v < -78.0 { -200.0 } else { v + self.ts[k] };
        }
        let mx = d6.iter().copied().fold(f32::NEG_INFINITY, f32::max).max(ds.iter().copied().fold(f32::NEG_INFINITY, f32::max));
        self.ref_level = (self.ref_level - 0.05).max(mx);
        let rel = |d: f32| ((d - (self.ref_level - 42.0)) / 42.0).clamp(0.0, 1.0);
        let mut b6 = [0f32; 6];
        for k in 0..6 {
            b6[k] = if logic == 1 { ((d6[k] + 60.0) / 46.0).clamp(0.0, 1.0) } else { rel(d6[k]).powf(1.5) };
        }
        let spec: Vec<f32> = ds.iter().map(|&d| rel(d).powf(1.5)).collect();
        Some(Frame { b6, spec, wave })
    }
}
