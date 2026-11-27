use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxParams {
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub surround: f32,
    pub cross: bool,
    pub dyn_amount: f32,
    pub soft: bool,
}

impl Default for FxParams {
    fn default() -> Self {
        Self {
            bass: 0.0,
            mid: 0.0,
            treble: 0.0,
            surround: 0.0,
            cross: false,
            dyn_amount: 0.0,
            soft: false,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

fn norm(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> [f32; 5] {
    [
        (b0 / a0) as f32,
        (b1 / a0) as f32,
        (b2 / a0) as f32,
        (a1 / a0) as f32,
        (a2 / a0) as f32,
    ]
}

fn shelf(high: bool, f0: f64, db: f64, sr: f64) -> [f32; 5] {
    let a = 10f64.powf(db / 40.0);
    let w = 2.0 * PI * f0 / sr;
    let (cs, sn) = (w.cos(), w.sin());
    let be = 2.0 * a.sqrt() * (sn / 2.0 * 2f64.sqrt());
    if high {
        norm(
            a * ((a + 1.0) + (a - 1.0) * cs + be),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cs),
            a * ((a + 1.0) + (a - 1.0) * cs - be),
            (a + 1.0) - (a - 1.0) * cs + be,
            2.0 * ((a - 1.0) - (a + 1.0) * cs),
            (a + 1.0) - (a - 1.0) * cs - be,
        )
    } else {
        norm(
            a * ((a + 1.0) - (a - 1.0) * cs + be),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cs),
            a * ((a + 1.0) - (a - 1.0) * cs - be),
            (a + 1.0) + (a - 1.0) * cs + be,
            -2.0 * ((a - 1.0) + (a + 1.0) * cs),
            (a + 1.0) + (a - 1.0) * cs - be,
        )
    }
}

fn peaking(f0: f64, db: f64, q: f64, sr: f64) -> [f32; 5] {
    let a = 10f64.powf(db / 40.0);
    let w = 2.0 * PI * f0 / sr;
    let (cs, sn) = (w.cos(), w.sin());
    let al = sn / (2.0 * q);
    norm(
        1.0 + al * a,
        -2.0 * cs,
        1.0 - al * a,
        1.0 + al / a,
        -2.0 * cs,
        1.0 - al / a,
    )
}

fn lowpass(f0: f64, sr: f64, q: f64) -> [f32; 5] {
    let w = 2.0 * PI * f0 / sr;
    let (cs, sn) = (w.cos(), w.sin());
    let al = sn / (2.0 * q);
    norm(
        (1.0 - cs) / 2.0,
        1.0 - cs,
        (1.0 - cs) / 2.0,
        1.0 + al,
        -2.0 * cs,
        1.0 - al,
    )
}

struct Section {
    coef: [f32; 5],
    ch: [Biquad; 2],
}

impl Section {
    fn new(coef: [f32; 5]) -> Self {
        Self {
            coef,
            ch: [
                Biquad {
                    b0: coef[0],
                    b1: coef[1],
                    b2: coef[2],
                    a1: coef[3],
                    a2: coef[4],
                    ..Default::default()
                },
                Biquad {
                    b0: coef[0],
                    b1: coef[1],
                    b2: coef[2],
                    a1: coef[3],
                    a2: coef[4],
                    ..Default::default()
                },
            ],
        }
    }

    fn set_coef(&mut self, coef: [f32; 5]) {
        self.coef = coef;
        for c in &mut self.ch {
            c.b0 = coef[0];
            c.b1 = coef[1];
            c.b2 = coef[2];
            c.a1 = coef[3];
            c.a2 = coef[4];
        }
    }
}

pub struct Fx {
    sr: f64,
    p: FxParams,
    dirty: bool,
    sections: Vec<Section>,
    cross: Section,
    surround_delay: Vec<f32>,
    surround_pos: usize,
    gain: f32,
}

impl Fx {
    pub fn new(sr: u32) -> Self {
        let sr = sr as f64;
        let delay_len = (0.011 * sr) as usize;
        let mut fx = Self {
            sr,
            p: FxParams::default(),
            dirty: true,
            sections: Vec::new(),
            cross: Section::new(lowpass(700.0, sr, 0.707)),
            surround_delay: vec![0.0; delay_len.max(1)],
            surround_pos: 0,
            gain: 1.0,
        };
        fx.reset();
        fx
    }

    pub fn set(&mut self, p: FxParams) {
        if p != self.p {
            self.p = p;
            self.dirty = true;
        }
    }

    pub fn reset(&mut self) {
        for s in &mut self.sections {
            for c in &mut s.ch {
                c.reset();
            }
        }
        self.cross.ch[0].reset();
        self.cross.ch[1].reset();
        self.surround_delay.fill(0.0);
        self.surround_pos = 0;
        self.gain = 1.0;
    }

    fn design(&mut self) {
        let p = self.p;
        let mut rows: Vec<[f32; 5]> = Vec::with_capacity(3);
        if p.bass.abs() > 0.05 {
            rows.push(shelf(false, 110.0, p.bass as f64, self.sr));
        }
        if p.mid.abs() > 0.05 {
            rows.push(peaking(2500.0, p.mid as f64, 0.9, self.sr));
        }
        if p.treble.abs() > 0.05 {
            rows.push(shelf(true, 7500.0, p.treble as f64, self.sr));
        }
        if rows.len() == self.sections.len() {
            for (s, c) in self.sections.iter_mut().zip(rows.iter()) {
                s.set_coef(*c);
            }
        } else {
            self.sections = rows.iter().map(|c| Section::new(*c)).collect();
        }
        self.dirty = false;
    }

    pub fn process(&mut self, data: &mut [f32]) {
        if self.dirty {
            self.design();
        }
        let frames = data.len() / 2;
        if frames == 0 {
            return;
        }
        let p = self.p;

        for s in &mut self.sections {
            for i in 0..frames {
                let l = s.ch[0].process(data[i * 2]);
                let r = s.ch[1].process(data[i * 2 + 1]);
                data[i * 2] = l;
                data[i * 2 + 1] = r;
            }
        }

        if p.surround > 1.0 {
            let a = p.surround as f64 / 100.0;
            let len = self.surround_delay.len();
            for i in 0..frames {
                let l = data[i * 2] as f64;
                let r = data[i * 2 + 1] as f64;
                let m = (l + r) * 0.5;
                let sd = (l - r) * 0.5;
                let late = self.surround_delay[self.surround_pos];
                self.surround_delay[self.surround_pos] = sd as f32;
                self.surround_pos += 1;
                if self.surround_pos >= len {
                    self.surround_pos = 0;
                }
                let s2 = sd * (1.0 + 0.9 * a) + late as f64 * 0.5 * a;
                let k = 1.0 - 0.12 * a;
                data[i * 2] = ((m + s2) * k) as f32;
                data[i * 2 + 1] = ((m - s2) * k) as f32;
            }
        }

        if p.cross {
            for i in 0..frames {
                let l = data[i * 2];
                let r = data[i * 2 + 1];
                let yl = self.cross.ch[0].process(r);
                let yr = self.cross.ch[1].process(l);
                data[i * 2] = l * 0.8 + yl * 0.36;
                data[i * 2 + 1] = r * 0.8 + yr * 0.36;
            }
        }

        if p.dyn_amount > 1.0 {
            let d = p.dyn_amount as f64 / 100.0;
            let mut sum = 0.0f64;
            for v in data.iter() {
                let v = *v as f64;
                sum += v * v;
            }
            let lvl = (sum / data.len() as f64).sqrt() + 1e-9;
            let mut new = self.gain;
            if lvl > 2e-3 {
                let tgt = 2.0f64.min(0.55f64.max((0.13 / lvl).powf(0.55 * d)));
                let coef = if tgt < self.gain as f64 { 0.5 } else { 0.03 };
                new = (self.gain as f64 + (tgt - self.gain as f64) * coef) as f32;
            }
            let start = self.gain;
            let step = if frames > 1 {
                (new - start) / (frames - 1) as f32
            } else {
                0.0
            };
            for i in 0..frames {
                let g = start + step * i as f32;
                data[i * 2] *= g;
                data[i * 2 + 1] *= g;
            }
            self.gain = new;
        }

        if p.soft {
            let k = 1.25f32.tanh();
            for v in data.iter_mut() {
                *v = (*v * 1.25).tanh() / k;
            }
        }

        let mut bad = false;
        for v in data.iter_mut() {
            let m = v.abs();
            if m > 0.8 {
                let sign = if *v < 0.0 { -1.0 } else { 1.0 };
                *v = sign * (0.8 + 0.2 * ((m - 0.8) / 0.2).tanh());
            }
            if !v.is_finite() {
                bad = true;
            }
        }
        if bad {
            self.reset();
            data.fill(0.0);
        }
    }
}
