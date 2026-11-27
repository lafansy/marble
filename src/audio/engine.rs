use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use arc_swap::ArcSwap;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleFormat, Stream, StreamConfig};
use parking_lot::{Mutex, RwLock};

use super::analysis::{self, Analysis};
use super::fx::{Fx, FxParams};
use super::resample::Resampler;

pub type SampleBuf = Arc<RwLock<Vec<i16>>>;

const INV_32768: f32 = 1.0 / 32768.0;

pub struct Shared {
    pub sr: u32,
    pub buf: ArcSwap<SampleBuf>,
    pub ana: ArcSwap<Option<Arc<Analysis>>>,
    pub filled: AtomicUsize,
    pub pos: AtomicUsize,
    pub pos_cb: AtomicUsize,
    pub pos_start: AtomicUsize,
    pub has_src: AtomicBool,
    pub want_play: AtomicBool,
    pub finished: AtomicBool,
    pub done: AtomicBool,
    pub muted: AtomicBool,
    pub volume: AtomicU32,
    pub rate: AtomicU32,
    pub fade_on: AtomicBool,
    pub fade_secs: AtomicU32,
    pub latency_frames: AtomicU64,
    pub generation: AtomicU64,
    pub t_cb_micros: AtomicU64,
    pub last_p_bits: AtomicU64,
    pub rate_cb_bits: AtomicU32,
    pub fx: Mutex<FxParams>,
}

fn fb(v: f32) -> u32 {
    v.to_bits()
}
fn ff(b: u32) -> f32 {
    f32::from_bits(b)
}

impl Shared {
    fn new(sr: u32) -> Self {
        Self {
            sr,
            buf: ArcSwap::new(Arc::new(Arc::new(RwLock::new(Vec::new())))),
            ana: ArcSwap::new(Arc::new(None)),
            filled: AtomicUsize::new(0),
            pos: AtomicUsize::new(0),
            pos_cb: AtomicUsize::new(0),
            pos_start: AtomicUsize::new(0),
            has_src: AtomicBool::new(false),
            want_play: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            done: AtomicBool::new(true),
            muted: AtomicBool::new(false),
            volume: AtomicU32::new(fb(0.64)),
            rate: AtomicU32::new(fb(1.0)),
            fade_on: AtomicBool::new(true),
            fade_secs: AtomicU32::new(fb(0.35)),
            latency_frames: AtomicU64::new((0.06 * sr as f64) as u64),
            generation: AtomicU64::new(0),
            t_cb_micros: AtomicU64::new(0),
            last_p_bits: AtomicU64::new(0.0f64.to_bits()),
            rate_cb_bits: AtomicU32::new(fb(1.0)),
            fx: Mutex::new(FxParams::default()),
        }
    }
}

struct Tail {
    /// Only the few frames needed for the crossfade are kept.
    samples: Vec<i16>,
    /// Absolute frame index of `samples[0]`.
    start: usize,
    pos: usize,
    filled: usize,
    rem: usize,
    total: usize,
    gain: f32,
}

struct CallbackState {
    fx: Fx,
    gain: f32,
    tail: Option<Tail>,
    stereo: Vec<f32>,
    out: Vec<f32>,
    pending_out_len: usize,
}

impl CallbackState {
    fn new(sr: u32) -> Self {
        Self {
            fx: Fx::new(sr),
            gain: 0.0,
            tail: None,
            stereo: Vec::new(),
            out: Vec::new(),
            pending_out_len: 0,
        }
    }
}

pub struct Engine {
    shared: Arc<Shared>,
    _stream: Option<Stream>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        let host = cpal::default_host();
        let device = host.default_output_device();
        let sr = device
            .as_ref()
            .and_then(|d| d.default_output_config().ok())
            .map(|c| c.sample_rate())
            .unwrap_or(48000);

        let shared = Arc::new(Shared::new(sr));

        let stream = device.and_then(|dev| build_stream(&dev, shared.clone()).ok());
        if let Some(s) = &stream {
            let _ = s.play();
        }

        Self { shared, _stream: stream }
    }

    pub fn sr(&self) -> u32 {
        self.shared.sr
    }
    pub fn has_src(&self) -> bool {
        self.shared.has_src.load(Ordering::Acquire)
    }
    pub fn filled(&self) -> usize {
        self.shared.filled.load(Ordering::Acquire)
    }
    pub fn active(&self) -> bool {
        self.shared.want_play.load(Ordering::Acquire)
    }
    pub fn want_play(&self) -> bool {
        self.shared.want_play.load(Ordering::Acquire)
    }
    pub fn finished(&self) -> bool {
        self.shared.finished.load(Ordering::Acquire)
    }
    pub fn analysis(&self) -> Option<Arc<Analysis>> {
        self.shared.ana.load_full().as_ref().clone()
    }
    pub fn set_muted(&self, m: bool) {
        self.shared.muted.store(m, Ordering::Release);
    }
    pub fn muted(&self) -> bool {
        self.shared.muted.load(Ordering::Acquire)
    }
    pub fn set_volume(&self, v: f32) {
        self.shared.volume.store(fb(v.clamp(0.0, 1.0)), Ordering::Release);
    }
    pub fn set_rate(&self, r: f32) {
        self.shared.rate.store(fb(r), Ordering::Release);
    }
    pub fn set_fade(&self, on: bool, secs: f32) {
        self.shared.fade_on.store(on, Ordering::Release);
        self.shared.fade_secs.store(fb(secs.max(0.0)), Ordering::Release);
    }
    pub fn set_fx(&self, p: FxParams) {
        *self.shared.fx.lock() = p;
    }

    pub fn sample(&self, idx: usize) -> (i16, i16) {
        let buf = self.shared.buf.load();
        let g = buf.read();
        let i = idx * 2;
        if i + 1 < g.len() {
            (g[i], g[i + 1])
        } else {
            (0, 0)
        }
    }

    pub fn play(&self) {
        self.shared.want_play.store(true, Ordering::Release);
        self.shared.finished.store(false, Ordering::Release);
    }
    pub fn pause(&self) {
        self.shared.want_play.store(false, Ordering::Release);
    }

    pub fn seek(&self, sec: f32) {
        let filled = self.shared.filled.load(Ordering::Acquire);
        let frame = ((sec.max(0.0) * self.shared.sr as f32) as usize).min(filled);
        self.shared.pos.store(frame, Ordering::Release);
        self.shared.pos_cb.store(frame, Ordering::Release);
        self.shared.pos_start.store(frame, Ordering::Release);
        self.shared.t_cb_micros.store(now_micros(), Ordering::Release);
        self.shared.last_p_bits.store((frame as f64).to_bits(), Ordering::Release);
    }

    pub fn position(&self) -> f32 {
        self.audible() / self.shared.sr as f32
    }

    pub fn audible(&self) -> f32 {
        let s = &self.shared;
        let sr = s.sr as f32;
        let filled = s.filled.load(Ordering::Acquire) as f32;
        let rate = ff(s.rate_cb_bits.load(Ordering::Acquire));
        let latency = s.latency_frames.load(Ordering::Acquire) as f32;
        let want = s.want_play.load(Ordering::Acquire);
        let has_src = s.has_src.load(Ordering::Acquire);

        let mut p = if !has_src {
            s.pos.load(Ordering::Acquire) as f32
        } else if !want {
            s.pos_cb.load(Ordering::Acquire) as f32
        } else {
            let pos_start = s.pos_start.load(Ordering::Acquire) as f32;
            let elapsed_us = now_micros().saturating_sub(s.t_cb_micros.load(Ordering::Acquire));
            let elapsed = elapsed_us as f32 / 1_000_000.0;
            pos_start + elapsed * sr * rate + latency
        };

        if !want {
            p = s.pos.load(Ordering::Acquire) as f32;
        }
        p = p.clamp(0.0, filled);

        let last = f64::from_bits(s.last_p_bits.load(Ordering::Acquire)) as f32;
        let mut out = p;
        if rate == 1.0 && last - 0.08 * sr < p && p < last {
            out = last;
        }
        s.last_p_bits.store((out as f64).to_bits(), Ordering::Release);
        out
    }

    pub fn load(&self, path: &Path, dur: f32) {
        let sr = self.shared.sr;
        let shared = self.shared.clone();

        let tail = if self.has_src() && self.active() && self.filled() > 0 {
            let n = (0.03 * sr as f32) as usize;
            let pos = self.shared.pos.load(Ordering::Acquire);
            let filled = self.shared.filled.load(Ordering::Acquire);
            let start = pos.saturating_sub(n);
            let samples = {
                let buf = self.shared.buf.load_full();
                let g = buf.read();
                let end = pos.min(filled).min(g.len() / 2);
                if start < end { g[start * 2..end * 2].to_vec() } else { Vec::new() }
            };
            Some(Tail {
                samples,
                start,
                pos,
                filled,
                rem: n,
                total: n.max(1),
                gain: ff(self.shared.volume.load(Ordering::Acquire)),
            })
        } else {
            None
        };
        *TAIL_PENDING.lock() = tail;

        let g = shared.generation.fetch_add(1, Ordering::AcqRel) + 1;
        shared.has_src.store(false, Ordering::Release);
        shared.want_play.store(false, Ordering::Release);
        shared.finished.store(false, Ordering::Release);
        shared.rate.store(fb(1.0), Ordering::Release);
        shared.ana.store(Arc::new(None));
        let cap = ((dur.max(0.0) + 3.0) * sr as f32) as usize;
        // `cap` is frames; the sample buffer stores interleaved stereo i16.
        let newbuf: SampleBuf = Arc::new(RwLock::new(vec![0i16; (cap * 2).max(sr as usize * 2)]));
        shared.buf.store(Arc::new(newbuf));
        shared.filled.store(0, Ordering::Release);
        shared.pos.store(0, Ordering::Release);
        shared.pos_cb.store(0, Ordering::Release);
        shared.pos_start.store(0, Ordering::Release);
        shared.last_p_bits.store(0.0f64.to_bits(), Ordering::Release);
        shared.done.store(false, Ordering::Release);
        shared.has_src.store(true, Ordering::Release);

        let path = path.to_path_buf();
        std::thread::spawn(move || decode_thread(g, path, shared, sr));
    }
}

fn now_micros() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as u64).unwrap_or(0)
}

static TAIL_PENDING: Mutex<Option<Tail>> = Mutex::new(None);

fn build_stream(dev: &cpal::Device, shared: Arc<Shared>) -> Result<Stream, cpal::Error> {
    let supported = dev.default_output_config().map_err(|_| cpal::Error::new(cpal::ErrorKind::DeviceNotAvailable))?;
    let sr = supported.sample_rate();
    let channels = supported.channels() as usize;
    let fmt = supported.sample_format();
    let config = StreamConfig {
        channels: supported.channels(),
        sample_rate: sr,
        buffer_size: BufferSize::Default,
    };
    let out_channels = channels.max(1);

    let err_fn = |_e: cpal::Error| {};
    let timeout = Some(Duration::from_millis(200));

    match fmt {
        SampleFormat::I16 => {
            let shared = shared.clone();
            let mut st = CallbackState::new(sr);
            dev.build_output_stream::<i16, _, _>(
                config,
                move |out: &mut [i16], info| {
                    st.pending_out_len = out.len(); render_stereo(&shared, &mut st, out_channels, info);
                    for (d, s) in out.iter_mut().zip(st.out.iter()) {
                        *d = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
                    }
                },
                err_fn,
                timeout,
            )
        }
        SampleFormat::U16 => {
            let shared = shared.clone();
            let mut st = CallbackState::new(sr);
            dev.build_output_stream::<u16, _, _>(
                config,
                move |out: &mut [u16], info| {
                    st.pending_out_len = out.len(); render_stereo(&shared, &mut st, out_channels, info);
                    for (d, s) in out.iter_mut().zip(st.out.iter()) {
                        *d = ((s.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0) as u16;
                    }
                },
                err_fn,
                timeout,
            )
        }
        _ => {
            let shared = shared.clone();
            let mut st = CallbackState::new(sr);
            dev.build_output_stream::<f32, _, _>(
                config,
                move |out: &mut [f32], info| {
                    st.pending_out_len = out.len(); render_stereo(&shared, &mut st, out_channels, info);
                    for (d, s) in out.iter_mut().zip(st.out.iter()) {
                        *d = s.clamp(-1.0, 1.0);
                    }
                },
                err_fn,
                timeout,
            )
        }
    }
}

fn render_stereo(shared: &Arc<Shared>, st: &mut CallbackState, out_channels: usize, info: &cpal::OutputCallbackInfo) {
    // Pick up a pending tail-crossfade request.
    if st.tail.is_none()
        && let Some(t) = TAIL_PENDING.lock().take() {
            st.tail = Some(t);
        }

    let sr = shared.sr;
    // We don't know out len yet inside closure; use a scratch sized by caller via out.
    // The closure passes `out`; we re-derive length from `st.out` after render. But we need length.
    // We stash out_len in st via a thread-local set by caller. Simpler: render using out_len from st.
    let out_len = st.pending_out_len;
    let frames = out_len / out_channels.max(1);
    let frames = frames.max(1);
    let stereo_len = frames * 2;
    st.stereo.resize(stereo_len, 0.0);
    for v in st.stereo.iter_mut() {
        *v = 0.0;
    }

    let want = shared.want_play.load(Ordering::Acquire);
    let has_src = shared.has_src.load(Ordering::Acquire);
    let mut rate = ff(shared.rate.load(Ordering::Acquire));
    let r = rate;
    let pos = shared.pos.load(Ordering::Acquire);
    let pos_start = pos;
    let fl = shared.filled.load(Ordering::Acquire);
    let done = shared.done.load(Ordering::Acquire);

    // Record callback timing.
    shared.pos_start.store(pos_start, Ordering::Release);

    let buf = shared.buf.load();

    if has_src && (want || st.gain > 0.002) {
        let guard = buf.read();
        let total = guard.len();
        let fl = fl.min(total / 2);
        if r == 1.0 {
            let n = frames.min(fl.saturating_sub(pos));
            for i in 0..n {
                let s = (pos + i) * 2;
                st.stereo[i * 2] = guard[s] as f32 * INV_32768;
                st.stereo[i * 2 + 1] = guard[s + 1] as f32 * INV_32768;
            }
            shared.pos.store(pos + n, Ordering::Release);
            if n < frames && done && want {
                shared.finished.store(true, Ordering::Release);
                shared.want_play.store(false, Ordering::Release);
            }
        } else {
            let need = (frames as f32 * r.abs()) as usize;
            let seg: Vec<(i16, i16)>;
            if r > 0.0 {
                let end = fl.min(pos + need);
                let start = pos.min(end);
                seg = (start..end).map(|i| (guard[i * 2], guard[i * 2 + 1])).collect();
                shared.pos.store(end, Ordering::Release);
            } else {
                let start = pos.saturating_sub(need);
                let mut v: Vec<(i16, i16)> = (start..pos.min(fl)).map(|i| (guard[i * 2], guard[i * 2 + 1])).collect();
                v.reverse();
                seg = v;
                shared.pos.store(start, Ordering::Release);
            }
            let seg_len = seg.len();
            let denom = need.max(1);
            let m = frames.min((frames * seg_len) / denom);
            if seg_len > 1 {
                for i in 0..m {
                    let x = if m > 1 { seg_len.saturating_sub(1) as f32 * i as f32 / (m - 1) as f32 } else { 0.0 };
                    let x0 = x.floor() as usize;
                    let x1 = (x0 + 1).min(seg_len - 1);
                    let frac = x - x0 as f32;
                    let (l0, r0) = seg[x0];
                    let (l1, r1) = seg[x1];
                    let l = (l0 as f32 + (l1 as f32 - l0 as f32) * frac) * INV_32768;
                    let rr = (r0 as f32 + (r1 as f32 - r0 as f32) * frac) * INV_32768;
                    st.stereo[i * 2] = l;
                    st.stereo[i * 2 + 1] = rr;
                }
            }
            if r < 0.0 && shared.pos.load(Ordering::Acquire) == 0 {
                rate = 1.0;
                shared.rate.store(fb(1.0), Ordering::Release);
            }
            if r > 0.0 && shared.pos.load(Ordering::Acquire) >= fl && done {
                shared.finished.store(true, Ordering::Release);
                shared.want_play.store(false, Ordering::Release);
                shared.rate.store(fb(1.0), Ordering::Release);
                rate = 1.0;
            }
        }
        drop(guard);
    }

    // DSP chain.
    let params = *shared.fx.lock();
    st.fx.set(params);
    st.fx.process(&mut st.stereo);

    // Gain ramp (fade in/out).
    let srf = sr as f32;
    let tg = if want && !shared.muted.load(Ordering::Acquire) {
        ff(shared.volume.load(Ordering::Acquire))
    } else {
        0.0
    };
    let fade_secs = if shared.fade_on.load(Ordering::Acquire) {
        ff(shared.fade_secs.load(Ordering::Acquire)).max(0.02)
    } else {
        0.02
    };
    let step = frames as f32 / (fade_secs * srf);
    let start = st.gain;
    let g1 = start + (tg - start).clamp(-step, step);
    let denom = (frames.saturating_sub(1)).max(1) as f32;
    for i in 0..frames {
        let g = start + (g1 - start) * i as f32 / denom;
        st.stereo[i * 2] *= g;
        st.stereo[i * 2 + 1] *= g;
    }
    st.gain = g1;

    // Tail crossfade of previous track.
    if let Some(t) = st.tail.as_mut() {
        let total = t.total.max(1);
        let tf = t.filled;
        let avail = (t.samples.len() / 2).saturating_sub(t.pos.saturating_sub(t.start));
        let n = frames.min(t.rem).min(tf.saturating_sub(t.pos)).min(avail);
        if n > 0 {
            let samples = &t.samples;
            let off = t.pos - t.start;
            let tdenom = n.max(1) as f32;
            for i in 0..n {
                let src = (off + i) * 2;
                if src + 1 >= samples.len() {
                    break;
                }
                let w = t.rem as f32 / total as f32 + (-1.0 / total as f32) * (i as f32 / tdenom.max(1.0));
                let add_l = samples[src] as f32 * INV_32768 * w * t.gain;
                let add_r = samples[src + 1] as f32 * INV_32768 * w * t.gain;
                st.stereo[i * 2] += add_l;
                st.stereo[i * 2 + 1] += add_r;
            }
            t.pos += n;
            t.rem -= n;
        }
        if n == 0 || t.rem == 0 {
            st.tail = None;
        }
    }

    // Clamp.
    for v in st.stereo.iter_mut() {
        *v = v.clamp(-1.0, 1.0);
    }

    // Map stereo to output channels.
    st.out.resize(out_len, 0.0);
    for i in 0..frames {
        let l = st.stereo[i * 2];
        let rr = st.stereo[i * 2 + 1];
        let base = i * out_channels;
        for c in 0..out_channels {
            st.out[base + c] = match c {
                0 => l,
                1 => rr,
                _ => 0.0,
            };
        }
    }

    // Publish position/time.
    shared.pos_cb.store(shared.pos.load(Ordering::Acquire), Ordering::Release);
    shared.t_cb_micros.store(now_micros(), Ordering::Release);
    shared.rate_cb_bits.store(fb(rate), Ordering::Release);

    let _ = info;
}

fn decode_thread(g: u64, path: std::path::PathBuf, shared: Arc<Shared>, sr: u32) {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::codecs::CodecParameters;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
    use symphonia::core::meta::MetadataOptions;

    let cancel = || shared.generation.load(Ordering::Acquire) != g;

    let run = || -> Result<(), symphonia::core::errors::Error> {
        let file = std::fs::File::open(&path).map_err(symphonia::core::errors::Error::IoError)?;
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let mss = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
        let mut format = symphonia::default::get_probe().probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )?;

        let track = format
            .first_track_known_codec(TrackType::Audio)
            .or_else(|| format.first_track(TrackType::Audio))
            .ok_or(symphonia::core::errors::Error::Unsupported("no audio track"))?;
        let track_id = track.id;
        let audio_params = match &track.codec_params {
            Some(CodecParameters::Audio(ap)) => ap.clone(),
            _ => return Err(symphonia::core::errors::Error::Unsupported("not audio")),
        };

        let mut decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&audio_params, &AudioDecoderOptions::default())?;

        let mut resampler: Option<Resampler> = None;
        let mut pending_stereo: Vec<[f32; 2]> = Vec::new();
        let mut out_stereo: Vec<[f32; 2]> = Vec::new();

        loop {
            if cancel() {
                return Ok(());
            }
            let packet = match format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => break,
                Err(symphonia::core::errors::Error::ResetRequired) => {
                    decoder.reset();
                    continue;
                }
                Err(_) => break,
            };
            if packet.track_id != track_id {
                continue;
            }
            let decoded = match decoder.decode(&packet) {
                Ok(d) => d,
                Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
                Err(symphonia::core::errors::Error::IoError(_)) => break,
                Err(_) => continue,
            };

            let spec = decoded.spec();
            let in_rate = spec.rate().max(1);
            let n_ch = spec.channels().count().max(1);
            let frames = decoded.frames();
            if frames == 0 {
                continue;
            }

            let mut interleaved = vec![0f32; frames * n_ch];
            decoded.copy_to_slice_interleaved::<f32, _>(&mut interleaved);

            pending_stereo.clear();
            for f in 0..frames {
                let base = f * n_ch;
                let l = interleaved[base];
                let r = if n_ch >= 2 { interleaved[base + 1] } else { l };
                pending_stereo.push([l, r]);
            }

            let rs = resampler.get_or_insert_with(|| Resampler::new(in_rate, sr));
            out_stereo.clear();
            rs.process(&pending_stereo, &mut out_stereo);
            append_i16(&shared, &out_stereo);
        }

        if let Some(rs) = resampler.as_mut() {
            out_stereo.clear();
            rs.flush(&mut out_stereo);
            append_i16(&shared, &out_stereo);
        }
        Ok(())
    };

    let _ = run();

    if shared.generation.load(Ordering::Acquire) == g {
        shared.done.store(true, Ordering::Release);
        let filled = shared.filled.load(Ordering::Acquire);
        let buf = shared.buf.load();
        let analysis = {
            let g = buf.read();
            analysis::compute_analysis(&g, filled, sr, &cancel)
        };
        if shared.generation.load(Ordering::Acquire) == g
            && let Some(a) = analysis {
                shared.ana.store(Arc::new(Some(Arc::new(a))));
            }
    }
}

fn append_i16(shared: &Arc<Shared>, stereo: &[[f32; 2]]) {
    if stereo.is_empty() {
        return;
    }
    let buf = shared.buf.load_full();
    let mut g = buf.write();
    let start = shared.filled.load(Ordering::Acquire);
    let need = (start + stereo.len()) * 2;
    if g.len() < need {
        g.resize(need + shared.sr as usize, 0);
    }
    for (i, s) in stereo.iter().enumerate() {
        let l = (s[0].clamp(-1.0, 1.0) * 32767.0) as i16;
        let r = (s[1].clamp(-1.0, 1.0) * 32767.0) as i16;
        let idx = (start + i) * 2;
        g[idx] = l;
        g[idx + 1] = r;
    }
    shared.filled.store(start + stereo.len(), Ordering::Release);
}
