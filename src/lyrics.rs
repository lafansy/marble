use once_cell::sync::Lazy;
use regex::Regex;

use crate::audio::Analysis;

pub const HOP: f32 = 0.01;

static TS: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[(\d+):(\d+(?:[.:]\d+)?)\]").unwrap());
static WT: Lazy<Regex> = Lazy::new(|| Regex::new(r"<(\d+):(\d+(?:\.\d+)?)>").unwrap());
static TOK: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\u{3040}-\u{30ff}\u{4e00}-\u{9fff}\u{ac00}-\ud7af]|[^\s\u{3040}-\u{30ff}\u{4e00}-\u{9fff}\u{ac00}-\ud7af]+").unwrap());
static CJKRE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\u{3040}-\u{30ff}\u{4e00}-\u{9fff}\u{ac00}-\ud7af]").unwrap());
static VRE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)[aeiouyàáâãäåæèéêëìíîïòóôõöøùúûüýÿœāēīōūаеёиоуыэюяіїєөүαεηιουωάέήίόύώəɛɔ]+").unwrap()
});
static SILENT_E: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)[bcdfghjklmnpqrstvwxz]e[sd]?$").unwrap());
static OFFSET_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[offset:\s*([+-]?\d+)\]").unwrap());
static META_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^\[[a-zA-Z]+:.*\]$").unwrap());

pub type Span = (usize, usize, f32, f32);

#[derive(Clone, Debug)]
pub struct Line {
    pub t: f32,
    pub end: f32,
    pub text: String,
    pub spans: Vec<Span>,
    pub real: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LyricsKind {
    Line,
    Plain,
    None,
}

pub struct Lyrics {
    pub kind: LyricsKind,
    pub lines: Vec<Line>,
}

pub fn syllables(w: &str) -> u32 {
    let w = w.to_lowercase();
    if CJKRE.is_match(&w) {
        return 1;
    }
    let mut n = VRE.find_iter(&w).count().max(1) as u32;
    if n > 1 && SILENT_E.is_match(&w) {
        n -= 1;
    }
    n
}

pub fn tokens(text: &str) -> Vec<(usize, usize)> {
    TOK.find_iter(text).map(|m| (m.start(), m.end())).collect()
}

fn word_weights(text: &str, tk: &[(usize, usize)]) -> Vec<f32> {
    tk.iter()
        .map(|&(a, b)| {
            let word = &text[a..b];
            let punct = text[..b].chars().last().map(|c| ",.!?;:…".contains(c)).unwrap_or(false);
            syllables(word) as f32 + if punct { 0.8 } else { 0.0 }
        })
        .collect()
}

pub fn estimate_words(text: &str, t0: f32, t1: f32) -> Vec<Span> {
    let tk = tokens(text);
    if tk.is_empty() {
        return Vec::new();
    }
    let w = word_weights(text, &tk);
    let tot: f32 = w.iter().sum::<f32>().max(1e-9);
    let dur = (t1 - t0).min(0.24 * tot + 0.5).max(0.4);
    let mut acc = 0.0f32;
    let mut out = Vec::with_capacity(tk.len());
    for ((a, b), wi) in tk.iter().zip(w.iter()) {
        let s0 = t0 + dur * acc / tot;
        acc += wi;
        out.push((*a, *b, s0, t0 + dur * acc / tot));
    }
    out
}

fn parse_ts(mm: &str, ss: &str) -> f32 {
    let ss = ss.replace(':', ".");
    mm.parse::<f32>().unwrap_or(0.0) * 60.0 + ss.parse::<f32>().unwrap_or(0.0)
}

pub fn parse_lyrics(text: &str) -> Lyrics {
    let mut lines: Vec<Line> = Vec::new();
    let mut plain: Vec<String> = Vec::new();
    let mut off = 0.0f32;
    if let Some(m) = OFFSET_RE.captures(text) {
        off = m[1].parse::<f32>().unwrap_or(0.0) / 1000.0;
    }

    for raw in text.replace('\r', "").split('\n') {
        let stamps: Vec<f32> = TS.captures_iter(raw).map(|c| parse_ts(&c[1], &c[2])).collect();
        let body_raw = TS.replace_all(raw, "").trim().to_string();
        if !stamps.is_empty() {
            let (body, spans) = parse_enhanced(&body_raw, off);
            let body = if body.is_empty() { "♪".to_string() } else { body };
            for mm in stamps {
                let t = mm - off;
                let real = !spans.is_empty() && !body.is_empty();
                lines.push(Line {
                    t,
                    end: t + 4.0,
                    text: body.clone(),
                    spans: if body == "♪" { Vec::new() } else { spans.clone() },
                    real,
                });
            }
        } else if !raw.trim().is_empty() && !META_RE.is_match(raw.trim()) {
            plain.push(raw.trim().to_string());
        }
    }

    if !lines.is_empty() {
        lines.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        let n = lines.len();
        for i in 0..n {
            lines[i].end = if i + 1 < n { lines[i + 1].t } else { lines[i].t + 5.0 };
            if lines[i].spans.is_empty() {
                lines[i].spans = estimate_words(&lines[i].text, lines[i].t, lines[i].end);
            }
        }
        Lyrics { kind: LyricsKind::Line, lines }
    } else if !plain.is_empty() {
        Lyrics {
            kind: LyricsKind::Plain,
            lines: plain.into_iter().map(|t| Line { t: 0.0, end: 0.0, spans: Vec::new(), real: false, text: t }).collect(),
        }
    } else {
        Lyrics { kind: LyricsKind::None, lines: Vec::new() }
    }
}

fn parse_enhanced(body: &str, off: f32) -> (String, Vec<Span>) {
    // WT.split equivalent
    // We need interleaved [pre, mm, ss, post, mm, ss, post...]. Use captures.
    let mut segments: Vec<(Option<f32>, String)> = Vec::new();
    let mut last_end = 0usize;
    let mut found = false;
    for cap in WT.captures_iter(body) {
        let m = cap.get(0).unwrap();
        found = true;
        let pre = &body[last_end..m.start()];
        let tk = parse_ts(&cap[1], &cap[2]);
        // The text following this stamp belongs to this stamp; attach pre to previous segment.
        if segments.is_empty() {
            segments.push((None, pre.to_string()));
        } else if let Some(lastseg) = segments.last_mut() {
            lastseg.1.push_str(pre);
        }
        segments.push((Some(tk), String::new()));
        last_end = m.end();
    }
    if !found {
        return (body.to_string(), Vec::new());
    }
    let tail = &body[last_end..];
    if let Some(lastseg) = segments.last_mut() {
        lastseg.1.push_str(tail);
    }

    // Build txt and spans.
    let mut txt = String::new();
    let mut spans: Vec<Span> = Vec::new();
    let n = segments.len();
    for k in 0..n {
        let (tk, sk) = &segments[k];
        let start = txt.len();
        if let Some(tk) = tk
            && !sk.trim().is_empty() {
                let nxt = segments[k + 1..].iter().find_map(|s| s.0).map(|x| x - off);
                let t0 = tk - off;
                let t1 = nxt.unwrap_or(tk + 0.5 - off);
                spans.push((start, start + sk.trim_end().len(), t0, t1));
            }
        txt.push_str(sk);
    }
    let lead = txt.len() - txt.trim_start().len();
    let body_trim = txt.trim().to_string();
    let blen = body_trim.len();
    let spans: Vec<Span> = spans
        .into_iter()
        .filter(|(a, _b, _x, _y)| a.saturating_sub(lead) < blen)
        .map(|(a, b, x, y)| (a.saturating_sub(lead), (b.saturating_sub(lead)).min(blen), x, y))
        .collect();
    (body_trim, spans)
}

// (RTL field removed; Line::rtl was never read.)

/// Audio-aligned word timing (see FlatPlayer `audio_words`).
pub fn audio_words(l: &Line, ana: Option<&Analysis>) -> Vec<Span> {
    let tk = tokens(&l.text);
    let ana = match ana {
        Some(a) if !tk.is_empty() => a,
        _ => return estimate_words(&l.text, l.t, l.end),
    };

    let a = (((l.t - 0.5) / HOP).max(0.0)) as usize;
    let b = ((((l.end + 0.25) / HOP) + 1.0) as usize).min(ana.vo.len());
    if b <= a {
        return estimate_words(&l.text, l.t, l.end);
    }
    let seg = &ana.vo[a..b];
    if seg.len() < 20 {
        return estimate_words(&l.text, l.t, l.end);
    }

    let mut sorted = seg.to_vec();
    sorted.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let lo = percentile(&sorted, 15.0);
    let hi = percentile(&sorted, 92.0);
    let thresh = lo + 0.38 * (hi - lo);
    let mut times: Vec<f32> = Vec::new();
    for (i, &v) in seg.iter().enumerate() {
        if v > thresh {
            times.push((a + i) as f32 * HOP);
        }
    }

    let w = word_weights(&l.text, &tk);
    let total: f32 = w.iter().sum::<f32>().max(1e-9);
    let ntok = tk.len();

    let st = times.iter().copied().find(|&t| t >= l.t - 0.3 && t <= l.t + 1.0).unwrap_or(l.t);
    let en = times.iter().copied().rev().find(|&t| t >= st + 0.3 && t <= l.end + 0.1);
    let mut e = en.unwrap_or_else(|| (l.end).min(st + 0.24 * total + 0.5));
    e = e.max(st + 0.3 + 0.08 * ntok as f32);

    let on = &ana.on;
    let on_slice = if b > a && b <= on.len() { &on[a..b] } else { &[][..] };
    let mut on_sorted = on_slice.to_vec();
    on_sorted.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let thr = if on_sorted.is_empty() { 0.0 } else { percentile(&on_sorted, 70.0) };

    // cumulative boundaries
    let mut cum = vec![0.0f32; ntok + 1];
    for i in 0..ntok {
        cum[i + 1] = cum[i] + w[i];
    }
    let mut bt: Vec<f32> = cum.iter().map(|c| st + (e - st) * c / total).collect();
    let r = ((e - st) / ntok as f32 * 0.35).min(0.14);

    for k in 1..ntok {
        let i0 = (((bt[k] - r) / HOP).max(0.0)) as usize;
        let i1 = ((((bt[k] + r) / HOP) + 1.0) as usize).min(on.len());
        if i1 > i0 {
            let mut j = i0;
            let mut best = f32::NEG_INFINITY;
            for (off, &v) in on[i0..i1].iter().enumerate() {
                if v > best {
                    best = v;
                    j = i0 + off;
                }
            }
            if on[j] > thr {
                let lo_bound = bt[k - 1] + 0.05;
                let hi_bound = e - 0.05 * (ntok - k) as f32;
                bt[k] = (j as f32 * HOP).clamp(lo_bound, hi_bound.max(lo_bound));
            }
        }
    }

    (0..ntok)
        .map(|k| (tk[k].0, tk[k].1, bt[k], bt[k + 1]))
        .collect()
}

fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let n = sorted.len();
    if n == 1 {
        return sorted[0];
    }
    let rank = (p / 100.0) * (n - 1) as f32;
    let lo = rank.floor() as usize;
    let hi = (lo + 1).min(n - 1);
    let frac = rank - lo as f32;
    sorted[lo] + (sorted[hi] - sorted[lo]) * frac
}
