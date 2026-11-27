use egui::{Color32, Pos2, Rect};

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    let a = (c.a() as f32 / 255.0 * a.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0).round() as u8)
}

pub fn plural(n: i64, a: &str, b: &str, c: &str) -> String {
    let n10 = n.rem_euclid(10);
    let n100 = n.rem_euclid(100);
    if n10 == 1 && n100 != 11 {
        a.to_string()
    } else if n10 > 1 && n10 < 5 && !(11..=14).contains(&n100) {
        b.to_string()
    } else {
        c.to_string()
    }
}

pub fn fmt(sec: f32) -> String {
    let s = sec.max(0.0) as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Apple-style squircle (continuous corner) as a polygon.
pub fn squircle(r: Rect, rad: f32) -> Vec<Pos2> {
    let x = r.left();
    let y = r.top();
    let w = r.width();
    let h = r.height();
    let d = (rad * 1.25).min(w / 2.0).min(h / 2.0);
    let k = d * 0.66;
    let mut pts = Vec::new();
    let cubic = |p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, out: &mut Vec<Pos2>| {
        let n = 12;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let mt = 1.0 - t;
            let px = mt * mt * mt * p0.x + 3.0 * mt * mt * t * p1.x + 3.0 * mt * t * t * p2.x + t * t * t * p3.x;
            let py = mt * mt * mt * p0.y + 3.0 * mt * mt * t * p1.y + 3.0 * mt * t * t * p2.y + t * t * t * p3.y;
            out.push(Pos2::new(px, py));
        }
    };
    pts.push(Pos2::new(x + d, y));
    pts.push(Pos2::new(x + w - d, y));
    cubic(Pos2::new(x + w - d, y), Pos2::new(x + w - d + k, y), Pos2::new(x + w, y + d - k), Pos2::new(x + w, y + d), &mut pts);
    pts.push(Pos2::new(x + w, y + h - d));
    cubic(Pos2::new(x + w, y + h - d), Pos2::new(x + w, y + h - d + k), Pos2::new(x + w - d + k, y + h), Pos2::new(x + w - d, y + h), &mut pts);
    pts.push(Pos2::new(x + d, y + h));
    cubic(Pos2::new(x + d, y + h), Pos2::new(x + d - k, y + h), Pos2::new(x, y + h - d + k), Pos2::new(x, y + h - d), &mut pts);
    pts.push(Pos2::new(x, y + d));
    cubic(Pos2::new(x, y + d), Pos2::new(x, y + d - k), Pos2::new(x + d - k, y), Pos2::new(x + d, y), &mut pts);
    pts
}
