use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Thumbnails kept for every track in the library (lists, album grid, bar).
pub const THUMB_MAX: u32 = 256;
/// The current track additionally keeps one large cover for the Now Playing
/// art and the fullscreen background.
pub const FULL_MAX: u32 = 1600;

pub const EXTS: &[&str] = &["mp3", "m4a", "aac", "flac", "ogg", "opus", "wav", "wma", "aiff"];
pub const UNKNOWN_ARTIST: &str = "Неизвестный исполнитель";
pub const UNKNOWN_ALBUM: &str = "Неизвестный альбом";

#[derive(Clone, Debug, Default)]
pub struct CoverImage {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

impl CoverImage {
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        let img = image::load_from_memory(data).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        Some(Self { rgba: img.into_raw(), w, h })
    }

    /// Shrink in place so that the longer side is at most `max`.
    pub fn capped(self, max: u32) -> Self {
        if self.w == 0 || self.h == 0 || (self.w <= max && self.h <= max) {
            return self;
        }
        let k = max as f32 / self.w.max(self.h) as f32;
        let w = ((self.w as f32 * k).round() as u32).max(1);
        let h = ((self.h as f32 * k).round() as u32).max(1);
        let CoverImage { rgba, w: sw, h: sh } = self;
        let src = match image::RgbaImage::from_raw(sw, sh, rgba) {
            Some(s) => s,
            None => return CoverImage { rgba: vec![0; (w * h * 4) as usize], w, h },
        };
        let resized = image::imageops::resize(&src, w, h, image::imageops::FilterType::Triangle);
        CoverImage { rgba: resized.into_raw(), w, h }
    }
}

#[derive(Clone, Debug)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f32,
    pub cover: Option<Arc<CoverImage>>,
    pub lyrics: String,
    pub hidden: bool,
    /// Lowercased "title artist album", used by the search filter.
    pub search_key: String,
}

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

pub fn read_text(p: &Path) -> String {
    let bytes = match std::fs::read(p) {
        Ok(b) => b,
        Err(_) => return String::new(),
    };
    decode_text(&bytes)
}

pub fn decode_text(bytes: &[u8]) -> String {
    // utf-8-sig
    let mut b = bytes;
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        b = &b[3..];
    }
    if let Ok(s) = std::str::from_utf8(b) {
        return s.to_string();
    }
    // cp1251
    let (s, _, had_err) = encoding_rs::WINDOWS_1251.decode(bytes);
    if !had_err {
        return s.into_owned();
    }
    // latin-1
    let s1252 = encoding_rs::WINDOWS_1252.decode(bytes).0;
    if !s1252.is_empty() {
        return s1252.into_owned();
    }
    bytes.iter().map(|&c| c as char).collect()
}

pub fn load_track(path: &Path) -> Option<Track> {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();

    let mut track = Track {
        path: path.to_path_buf(),
        title: stem.clone(),
        artist: UNKNOWN_ARTIST.to_string(),
        album: UNKNOWN_ALBUM.to_string(),
        duration: 0.0,
        cover: None,
        lyrics: String::new(),
        hidden: false,
        search_key: String::new(),
    };

    if let Ok(tagged) = lofty::read_from_path(path) {
        use lofty::file::{AudioFile, TaggedFileExt};
        use lofty::tag::ItemKey;

        track.duration = tagged.properties().duration().as_secs_f32();

        let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
        if let Some(tag) = tag {
            if let Some(t) = tag.get_string(ItemKey::TrackTitle)
                && !t.is_empty() {
                    track.title = t.to_string();
                }
            if let Some(a) = tag.get_string(ItemKey::TrackArtist)
                && !a.is_empty() {
                    track.artist = a.to_string();
                }
            if let Some(a) = tag.get_string(ItemKey::AlbumTitle)
                && !a.is_empty() {
                    track.album = a.to_string();
                }
            track.lyrics = tag
                .get_string(ItemKey::UnsyncLyrics)
                .or_else(|| tag.get_string(ItemKey::Lyrics))
                .unwrap_or("")
                .to_string();

            let mut data: Option<&[u8]> = tag.pictures().first().map(|p| p.data());
            // Some formats expose pictures on the tagged file, not the tag.
            for t in tagged.tags() {
                if data.is_none() {
                    data = t.pictures().first().map(|p| p.data());
                }
            }
            if let Some(d) = data {
                track.cover = CoverImage::from_bytes(d).map(|c| Arc::new(c.capped(THUMB_MAX)));
            }
        }
    }

    // Sidecar .lrc overrides embedded lyrics.
    let lrc = path.with_extension("lrc");
    if lrc.exists() {
        track.lyrics = read_text(&lrc);
    }

    track.search_key = format!("{} {} {}", track.title, track.artist, track.album).to_lowercase();
    Some(track)
}

/// Large cover for the current track only (Now Playing art / fullscreen).
pub fn load_cover_full(path: &Path) -> Option<CoverImage> {
    use lofty::file::TaggedFileExt;
    let tagged = lofty::read_from_path(path).ok()?;
    let mut data: Option<&[u8]> = None;
    for t in tagged.tags() {
        if data.is_none() {
            data = t.pictures().first().map(|p| p.data());
        }
    }
    if data.is_none()
        && let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            data = tag.pictures().first().map(|p| p.data());
        }
    CoverImage::from_bytes(data?).map(|c| c.capped(FULL_MAX))
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let v = max;
    let s = if max <= 0.0 { 0.0 } else { d / max };
    let h = if d <= 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    (h, s, v)
}

#[derive(Clone, Copy, Debug)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

pub fn dominant(img: Option<&CoverImage>) -> Rgb {
    let img = match img {
        Some(i) if i.w > 0 && i.h > 0 => i,
        _ => return Rgb { r: 58, g: 58, b: 66 },
    };
    // Average colour of the whole cover (Qt `img.scaled(1, 1)` equivalent),
    // computed in place to avoid cloning the full bitmap.
    let px = (img.w as usize) * (img.h as usize);
    if px == 0 || img.rgba.len() < px * 4 {
        return Rgb { r: 58, g: 58, b: 66 };
    }
    let mut ar = 0f64;
    let mut ag = 0f64;
    let mut ab = 0f64;
    for c in img.rgba[..px * 4].as_chunks::<4>().0 {
        ar += c[0] as f64;
        ag += c[1] as f64;
        ab += c[2] as f64;
    }
    let n = px as f64;
    let r = (ar / n / 255.0) as f32;
    let g = (ag / n / 255.0) as f32;
    let b = (ab / n / 255.0) as f32;
    let (h, s, _v) = rgb_to_hsv(r, g, b);
    let hue = h as i32;
    let sat255 = (s * 255.0) as i32;
    let sat = (sat255 * 13 / 10 + if sat255 > 25 { 30 } else { 0 }).min(255);
    let val = 150;
    hsv_to_rgb(hue.max(0) as f32, sat as f32 / 255.0, val as f32 / 255.0)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Rgb {
    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h as i32 / 60).rem_euclid(6) {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Rgb {
        r: (((r + m) * 255.0).round() as i32).clamp(0, 255) as u8,
        g: (((g + m) * 255.0).round() as i32).clamp(0, 255) as u8,
        b: (((b + m) * 255.0).round() as i32).clamp(0, 255) as u8,
    }
}

fn convolve_same(a: &[f32], k: usize, val: f32) -> Vec<f32> {
    let n = a.len(); let mut out = vec![0.0; n]; let half = k / 2;
    for (i, slot) in out.iter_mut().enumerate() { let mut s = 0.0; for j in 0..k { let idx = i as isize + j as isize - half as isize; if idx >= 0 && (idx as usize) < n { s += a[idx as usize]; } } *slot = s * val; }
    out
}

fn convolve_valid(a: &[f32], k: usize) -> Vec<f32> {
    if k == 0 || a.len() < k { return Vec::new(); }
    let mut out = Vec::with_capacity(a.len() - k + 1);
    for i in 0..=(a.len() - k) { let mut s = 0.0; for j in 0..k { s += a[i + j]; } out.push(s); }
    out
}

fn arr_rgba(img: &CoverImage, w: u32, h: u32) -> image::RgbaImage {
    let src = image::RgbaImage::from_raw(img.w, img.h, img.rgba.clone()).unwrap_or_else(|| image::RgbaImage::new(img.w, img.h));
    image::imageops::resize(&src, w.max(1), h.max(1), image::imageops::FilterType::Triangle)
}

/// FlatPlayer `_stretch_w`: saliency-weighted horizontal stretch on a Wt-wide image (4-channel).
fn stretch_w(a: &image::RgbaImage, wt: u32) -> image::RgbaImage {
    let h = a.height(); let w = a.width(); let e = wt as i64 - w as i64;
    if e <= 0 {
        // resample columns linspace(0,w-1,Wt).astype(int)
        let mut out = image::RgbaImage::new(wt.max(1), h);
        for x in 0..wt { let sx = ((x as f32 / (wt.max(1) - 1).max(1) as f32) * (w.max(1) - 1) as f32).floor() as u32; let sx = sx.min(w - 1); for y in 0..h { out.put_pixel(x, y, *a.get_pixel(sx, y)); } }
        return out;
    }
    let e = e as f32;
    let g = |x: u32, y: u32| { let p = a.get_pixel(x, y); (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0 };
    let sat = |x: u32, y: u32| { let p = a.get_pixel(x, y); let mx = p[0].max(p[1]).max(p[2]) as f32; let mn = p[0].min(p[1]).min(p[2]) as f32; mx - mn };
    // saliency per pixel
    let mut colsum = vec![0.0f32; w as usize];
    for y in 0..h { for x in 0..w {
        let gx = (g(x, y) - if x > 0 { g(x - 1, y) } else { g(x, y) }).abs();
        let gy = (g(x, y) - if y > 0 { g(x, y - 1) } else { g(x, y) }).abs();
        let s = gx + gy + 0.4 * sat(x, y);
        colsum[x as usize] += s;
    } }
    // smooth column sums (convolve ones(9)/9 'same')
    let mut c = convolve_same(&colsum, 9, 1.0 / 9.0);
    let cmax = c.iter().cloned().fold(0.0f32, f32::max);
    for v in c.iter_mut() { *v /= cmax + 1e-6; }
    // center-prior weighting
    for (i, v) in c.iter_mut().enumerate() {
        let pos = if w > 1 { i as f32 / (w - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
        *v *= 0.55 + 0.45 * (-(pos / 0.55).powi(2)).exp();
    }
    let gw_sum: f32 = c.iter().map(|&v| (1.0 - v).powi(2) + 0.04).sum();
    let mut ex = vec![0.0f32; w as usize];
    for i in 0..w as usize { ex[i] = e * ((1.0 - c[i]).powi(2) + 0.04) / gw_sum.max(1e-9); }
    // X = cumsum(1+ex) - (1+ex)/2
    let mut x = vec![0.0f32; w as usize]; let mut acc = 0.0f32;
    for i in 0..w as usize { acc += 1.0 + ex[i]; x[i] = acc - (1.0 + ex[i]) / 2.0; }
    // Xp = arange(w); np.interp(arange(Wt)+.5, X, arange(w))
    let mut pos = vec![0.0f32; wt as usize];
    for (out_x, slot) in pos.iter_mut().enumerate().take(wt as usize) {
        let xv = out_x as f32 + 0.5;
        // linear interp on Xp=arange(w), fp=X  -> invert. We need interp(xv, X, arange(w)).
        // find segment in X
        if xv <= x[0] { *slot = 0.0; continue; }
        if xv >= x[w as usize - 1] { *slot = w as f32 - 1.0; continue; }
        // X increasing
        let mut lo = 0usize; let mut hi = w as usize - 1;
        while hi - lo > 1 { let mid = (lo + hi) / 2; if x[mid] <= xv { lo = mid; } else { hi = mid; } }
        let f = (xv - x[lo]) / (x[hi] - x[lo] + 1e-9);
        // Xp = arange(w): lo->lo, hi->hi
        *slot = lo as f32 + f;
    }
    let mut out = image::RgbaImage::new(wt.max(1), h);
    for ox in 0..wt { let p = pos[ox as usize].clamp(0.0, w as f32 - 1.0); let i0 = p.floor() as u32; let i1 = (i0 + 1).min(w - 1); let f = p - i0 as f32;
        for y in 0..h { let p0 = a.get_pixel(i0, y); let p1 = a.get_pixel(i1, y); let mut px = image::Rgba([0u8;4]); for ch in 0..4 { px[ch] = (p0[ch] as f32 * (1.0 - f) + p1[ch] as f32 * f).round().clamp(0.0,255.0) as u8; } out.put_pixel(ox, y, px); }
    }
    out
}

/// Saliency-weighted horizontal stretch (see FlatPlayer `smart_stretch`).
pub fn smart_stretch(img: &CoverImage, w: u32, h: u32) -> CoverImage {
    let wt = (w / 2).max(96); let ht = (h / 2).max(96);
    let (mut w0, mut h0) = (img.w, img.h); let mut work = img.clone();
    if w0 == 0 || h0 == 0 { return CoverImage { rgba: vec![0; (wt * ht * 4) as usize], w: wt, h: ht }; }
    
    let final_img = if wt as f32 / ht as f32 >= w0 as f32 / h0 as f32 {
        let need = (wt as f32 / ht as f32) / (w0 as f32 / h0 as f32);
        if need > 2.1 {
            // choose most content-rich horizontal band
            let small = arr_rgba(&work, 96, 96);
            let k = ((96.0 * (2.1 / need)) as u32).max(2);
            // rows saliency = sum |dy| + |dx|
            let mut sal = vec![0.0f32; 96];
            for y in 0..96u32 { for x in 0..96u32 {
                let p = small.get_pixel(x, y); let gv = (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0;
                let left = if x > 0 { let q = small.get_pixel(x - 1, y); (q[0] as f32 + q[1] as f32 + q[2] as f32) / 3.0 } else { gv };
                let up = if y > 0 { let q = small.get_pixel(x, y - 1); (q[0] as f32 + q[1] as f32 + q[2] as f32) / 3.0 } else { gv };
                sal[y as usize] += (gv - up).abs() + (gv - left).abs();
            } }
            let win = convolve_valid(&sal, k as usize);
            let y0_idx = win.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).map(|(i, _)| i).unwrap_or(0);
            let y0 = (y0_idx as f32 / 96.0 * h0 as f32) as u32;
            let keep_h = ((h0 as f32 * (2.1 / need)).round() as u32).max(1).min(h0 - y0);
            let src = image::RgbaImage::from_raw(w0, h0, work.rgba.clone()).unwrap_or_else(|| image::RgbaImage::new(w0, h0));
            let cropped = image::imageops::crop_imm(&src, 0, y0, w0, keep_h).to_image();
            work = CoverImage { rgba: cropped.into_raw(), w: w0, h: keep_h };
            w0 = work.w; h0 = work.h;
        }
        // scaled to (Ht * w0/h0, Ht) then _stretch_w to Wt
        let sw = (ht as f32 * w0 as f32 / h0 as f32).max(2.0).round() as u32;
        let scaled = arr_rgba(&work, sw, ht);
        let stretched = stretch_w(&scaled, wt);
        image::imageops::resize(&stretched, wt, ht, image::imageops::FilterType::Triangle)
    } else {
        // transpose trick: stretch horizontally on transposed image
        let sw = wt; let sh = (wt as f32 * h0 as f32 / w0 as f32).max(2.0).round() as u32;
        let scaled = arr_rgba(&work, sw, sh);
        // transpose
        let mut t = image::RgbaImage::new(scaled.height(), scaled.width());
        for y in 0..scaled.height() { for x in 0..scaled.width() { t.put_pixel(y, x, *scaled.get_pixel(x, y)); } }
        let stretched = stretch_w(&t, ht);
        // transpose back
        let mut back = image::RgbaImage::new(stretched.height(), stretched.width());
        for y in 0..stretched.height() { for x in 0..stretched.width() { back.put_pixel(y, x, *stretched.get_pixel(x, y)); } }
        image::imageops::resize(&back, wt, ht, image::imageops::FilterType::Triangle)
    };
    CoverImage { rgba: final_img.into_raw(), w: wt, h: ht }
}