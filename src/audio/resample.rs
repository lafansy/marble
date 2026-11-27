use std::f64::consts::PI;

const TAPS: usize = 32;
const HALF: usize = TAPS / 2;

pub struct Resampler {
    ratio: f64,
    cutoff: f64,
    pending: Vec<[f32; 2]>,
    pos: f64,
    produced: u64,
    total_in: u64,
    flushed: bool,
}

impl Resampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        let ratio = out_rate as f64 / in_rate.max(1) as f64;
        let cutoff = ratio.min(1.0) * 0.92;
        Self {
            ratio,
            cutoff,
            pending: Vec::with_capacity(8192),
            pos: 0.0,
            produced: 0,
            total_in: 0,
            flushed: false,
        }
    }

    fn kernel(&self, x: f64) -> f64 {
        if x.abs() < 1e-12 {
            1.0
        } else {
            let px = PI * x;
            px.sin() / px
        }
    }

    fn emit(&self, out: &mut Vec<[f32; 2]>) {
        let center = self.pos;
        let base = center.floor() as isize - HALF as isize + 1;
        let frac = center - center.floor();
        let mut weights = [0.0f64; TAPS];
        let mut sum = 0.0;
        for (k, w) in weights.iter_mut().enumerate() {
            let d = (k as f64 - (HALF as f64 - 1.0)) - frac;
            let window = 0.5 + 0.5 * (PI * d / HALF as f64).cos();
            let v = self.kernel(d * self.cutoff) * window * self.cutoff;
            *w = v;
            sum += v;
        }
        if sum.abs() < 1e-9 {
            sum = 1.0;
        }
        let mut l = 0.0f64;
        let mut r = 0.0f64;
        for (k, w) in weights.iter().enumerate() {
            let idx = base + k as isize;
            if idx >= 0 && (idx as usize) < self.pending.len() {
                let s = self.pending[idx as usize];
                l += s[0] as f64 * w;
                r += s[1] as f64 * w;
            }
        }
        out.push([(l / sum) as f32, (r / sum) as f32]);
    }

    fn trim(&mut self) {
        let keep = (self.pos.floor() as isize - HALF as isize - 1).max(0) as usize;
        if keep > 0 && keep <= self.pending.len() {
            self.pending.drain(..keep);
            self.pos -= keep as f64;
        }
    }

    pub fn process(&mut self, input: &[[f32; 2]], out: &mut Vec<[f32; 2]>) {
        self.pending.extend_from_slice(input);
        self.total_in += input.len() as u64;
        self.run(out);
        self.trim();
    }

    pub fn flush(&mut self, out: &mut Vec<[f32; 2]>) {
        if self.flushed {
            return;
        }
        self.flushed = true;
        let pad = TAPS + 4;
        self.pending.extend(std::iter::repeat_n([0.0f32; 2], pad));
        self.run(out);
    }

    fn run(&mut self, out: &mut Vec<[f32; 2]>) {
        let target = (self.total_in as f64 * self.ratio).floor() as u64;
        while self.produced < target {
            if (self.pos + HALF as f64) >= self.pending.len() as f64 {
                break;
            }
            self.emit(out);
            self.produced += 1;
            self.pos += 1.0 / self.ratio;
        }
    }
}
