use ab_glyph::{Font, FontVec, ScaleFont};
use tiny_skia::*;

/// шрифт программы: нужен и окнам, и пометкам, которые рисуются в файл
pub static FONT: std::sync::OnceLock<FontVec> = std::sync::OnceLock::new();

/// стиль кольца: 0 классика, 1 только значки (подпись у выбранного сектора), 2 широкие зазоры
pub static STYLE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub const SIZE: u32 = 480;
const C: f32 = 240.0;

pub enum Center {
    Empty,
    /// курсор вернулся с кольца: отпускание отменит перенос
    Cancel,
    File { name: String, size: u64 },
    /// быстрое кольцо: название и версия программы, едва заметно
    Brand(String),
    /// new = None, пока оценка считается
    Shrink { name: String, old: u64, new: Option<u64>, note: String },
}

pub fn human(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 { format!("{:.2} ГБ", b / 1073741824.0) }
    else if b >= 1e6 { format!("{:.1} МБ", b / 1048576.0) }
    else { format!("{:.0} КБ", (b / 1024.0).max(1.0)) }
}

pub fn paint(r: u8, g: u8, b: u8, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(r, g, b, a);
    p.anti_alias = true;
    p
}

thread_local! {
    /// масштаб отрисовки кольца: 1.0 в программе, больше - для картинок в README
    static SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}
fn k() -> f32 { SCALE.with(|s| s.get()) }

/// рисует с увеличением: всё кольцо получается в k раз крупнее и чётче (не растянутая картинка, а настоящая отрисовка)
#[allow(dead_code)]
pub fn with_scale<R>(factor: f32, f: impl FnOnce() -> R) -> R {
    let before = SCALE.with(|s| s.replace(factor));
    let out = f();
    SCALE.with(|s| s.set(before));
    out
}

/// точка на окружности вокруг центра кольца; радиус задаётся для масштаба 1, результат уже в пикселях картинки
fn polar(deg: f32, r: f32) -> (f32, f32) { (C * k() + r * k() * deg.to_radians().cos(), C * k() + r * k() * deg.to_radians().sin()) }

fn segment(from: f32, to: f32, inner: f32, outer: f32) -> Option<Path> {
    let mut b = PathBuilder::new();
    let steps = ((to - from) / 3.0).ceil() as i32;
    let at = |i: i32| from + (to - from) * i as f32 / steps as f32;
    let (x, y) = polar(from, outer);
    b.move_to(x, y);
    for i in 1..=steps { let (x, y) = polar(at(i), outer); b.line_to(x, y); }
    for i in (0..=steps).rev() { let (x, y) = polar(at(i), inner); b.line_to(x, y); }
    b.close();
    b.finish()
}

/// текст по центру точки; длинное имя обрезается многоточием
pub fn text(map: &mut Pixmap, font: &FontVec, value: &str, x: f32, y: f32, px: f32, color: [u8; 4], max: f32) { text_at(map, font, value, x, y, px, color, max, true) }

/// center = false: x - левый край текста
#[allow(clippy::too_many_arguments)]
pub fn text_at(map: &mut Pixmap, font: &FontVec, value: &str, x: f32, y: f32, px: f32, color: [u8; 4], max: f32, center: bool) {
    let f = font.as_scaled(px);
    let width = |s: &str| s.chars().map(|c| f.h_advance(f.glyph_id(c))).sum::<f32>();
    let mut shown = value.to_string();
    if width(&shown) > max {
        while !shown.is_empty() && width(&shown) + width("…") > max { shown.pop(); }
        shown.push('…');
    }
    let (mut pen, base) = (if center { x - width(&shown) / 2.0 } else { x }, y + (f.ascent() + f.descent()) / 2.0);
    let (w, h) = (map.width() as i32, map.height() as i32);
    for c in shown.chars() {
        let mut glyph = f.scaled_glyph(c);
        glyph.position = ab_glyph::point(pen, base);
        pen += f.h_advance(glyph.id);
        let Some(outline) = font.outline_glyph(glyph) else { continue };
        let b = outline.px_bounds();
        let data = map.pixels_mut();
        outline.draw(|gx, gy, cover| {
            let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
            if px < 0 || py < 0 || px >= w || py >= h { return; }
            let a = cover.min(1.0) * color[3] as f32 / 255.0;
            let d = &mut data[(py * w + px) as usize];
            let mix = |src: u8, dst: u8| (src as f32 * a + dst as f32 * (1.0 - a)).round() as u8;
            let alpha = mix(255, d.alpha());
            *d = PremultipliedColorU8::from_rgba(mix(color[0], d.red()).min(alpha), mix(color[1], d.green()).min(alpha), mix(color[2], d.blue()).min(alpha), alpha).unwrap_or(*d);
        });
    }
}

/// внешняя дуга: угол родителя, подписи, выбранный пункт
/// 0 тёмная, 1 светлая, 2 полночь, 3 графит, 4 оникс
pub fn colors(palette: usize) -> ((u8, u8, u8), [u8; 4]) {
    match palette {
        1 => ((246, 246, 248), [28, 30, 36, 255]),
        2 => ((12, 20, 52), [232, 238, 255, 255]),
        3 => ((58, 60, 66), [244, 245, 247, 255]),
        4 => ((0, 0, 0), [240, 241, 244, 255]),
        _ => ((30, 32, 38), [240, 241, 244, 255]),
    }
}

/// галочка выбранного пункта
/// ободок цвета текста отделяет галочку от сектора того же цвета
fn check(map: &mut Pixmap, x: f32, y: f32, accent: (u8, u8, u8), rim: [u8; 4]) {
    let k = k();
    if let Some(c) = PathBuilder::from_circle(x, y, 9.0 * k) {
        map.fill_path(&c, &paint(accent.0, accent.1, accent.2, 255), FillRule::Winding, Transform::identity(), None);
        map.stroke_path(&c, &paint(rim[0], rim[1], rim[2], 200), &Stroke { width: 1.5 * k, ..Stroke::default() }, Transform::identity(), None);
    }
    let mut b = PathBuilder::new();
    b.move_to(x - 4.0 * k, y); b.line_to(x - 1.0 * k, y + 3.5 * k); b.line_to(x + 4.5 * k, y - 3.5 * k);
    if let Some(p) = b.finish() { map.stroke_path(&p, &paint(255, 255, 255, 255), &Stroke { width: 2.0 * k, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() }, Transform::identity(), None); }
}

pub struct Arc<'a> { pub mid: f32, pub labels: &'a [&'a str], pub hover: Option<usize>, pub t: f32, pub icons: &'a [&'a str], pub marks: &'a [bool] }

#[allow(clippy::too_many_arguments)]
/// body - непрозрачность подложки секторов (0..255)
pub fn ring(font: &FontVec, labels: &[&str], icons: &[&str], marks: &[bool], pop: f32, hover: Option<usize>, arc: Option<Arc>, fading: Option<Arc>, center: &Center, palette: usize, accent: (u8, u8, u8), body: u8) -> Pixmap {
    let k = k();
    let style = STYLE.load(std::sync::atomic::Ordering::Relaxed);
    let size = (SIZE as f32 * k).round() as u32;
    let c = C * k;
    let mut map = Pixmap::new(size, size).expect("pixmap");
    let (base, ink) = colors(palette);
    // оникс должен быть заметно чернее остальных тем
    let body = if palette == 4 { body.saturating_add(60) } else { body };
    let step = 360.0 / labels.len().max(1) as f32;
    if style == 0 {
        // мягкая тень под кольцом
        for i in 0..7 {
            if let Some(ring) = PathBuilder::from_circle(c, c + 2.0 * k, (156.0 + i as f32) * k) { map.stroke_path(&ring, &paint(0, 0, 0, 34 - i * 5), &Stroke { width: 1.5 * k, ..Stroke::default() }, Transform::identity(), None); }
        }
        for (i, label) in labels.iter().enumerate() {
            let mid = -90.0 + step * i as f32;
            let hot = hover == Some(i);
            let fill = if hot { paint(accent.0, accent.1, accent.2, 255) } else { paint(base.0, base.1, base.2, body) };
            // выбранный сектор плавно выдвигается наружу
            let lift = if hot { 8.0 * (1.0 - (1.0 - pop).powi(3)) } else { 0.0 };
            if let Some(p) = segment(mid - step / 2.0, mid + step / 2.0, 66.0, 156.0 + lift) {
                map.fill_path(&p, &fill, FillRule::Winding, Transform::identity(), None);
                // свет сверху вниз даёт объём
                let mut glow = Paint::default();
                glow.anti_alias = true;
                if let Some(g) = LinearGradient::new(Point::from_xy(c, c - 160.0 * k), Point::from_xy(c, c + 160.0 * k),
                    vec![GradientStop::new(0.0, Color::from_rgba8(255, 255, 255, if palette == 4 { 6 } else { 26 })), GradientStop::new(1.0, Color::from_rgba8(0, 0, 0, 38))], SpreadMode::Pad, Transform::identity()) {
                    glow.shader = g;
                    map.fill_path(&p, &glow, FillRule::Winding, Transform::identity(), None);
                }
                // у почти чёрных тем тонкая светлая кромка; она идёт по самому сектору и выдвигается вместе с ним
                if matches!(palette, 2 | 4) {
                    map.stroke_path(&p, &paint(255, 255, 255, 60), &Stroke { width: 1.5 * k, ..Stroke::default() }, Transform::identity(), None);
                }
            }
            let (x, y) = polar(mid, 111.0 + lift / 2.0);
            let color = if hot { [24, 14, 4, 255] } else { ink };
            crate::icons::draw(&mut map, icons.get(i).copied().unwrap_or(""), x, y - 10.0 * k, 1.1 * k, color);
            text(&mut map, font, label, x, y + 14.0 * k, (if labels.len() > 7 { 13.0 } else { 15.0 }) * k, color, 84.0 * k);
            if marks.get(i) == Some(&true) { check(&mut map, x + 34.0 * k, y - 24.0 * k, accent, ink); }
        }
        // зазоры одинаковой ширины между секторами
        let mut gap = paint(0, 0, 0, 255);
        gap.blend_mode = BlendMode::Clear;
        for i in 0..labels.len() {
            let deg = -90.0 + step * (i as f32 + 0.5);
            let mut b = PathBuilder::new();
            let (x, y) = polar(deg, 60.0); b.move_to(x, y);
            let (x, y) = polar(deg, 170.0); b.line_to(x, y);
            if let Some(p) = b.finish() { map.stroke_path(&p, &gap, &Stroke { width: 3.0 * k, ..Stroke::default() }, Transform::identity(), None); }
        }
    } else {
        sectors_alt(&mut map, font, labels, icons, marks, pop, hover, style, palette, base, ink, accent, body);
    }
    // уходящие кружки рисуются под новыми: прежний сектор плавно втягивает их, пока новый выпускает свои
    for a in fading.iter().chain(arc.iter()) { bubbles(&mut map, font, a, base, ink, accent); }
    let disc = |map: &mut Pixmap, p: &Paint| if let Some(d) = PathBuilder::from_circle(c, c, 60.0 * k) { map.fill_path(&d, p, FillRule::Winding, Transform::identity(), None) };
    let soft = |a: u8| [ink[0], ink[1], ink[2], a];
    match center {
        Center::Empty => {}
        Center::Cancel => {
            disc(&mut map, &paint(0, 0, 0, 110));
            let mut b = PathBuilder::new();
            b.move_to(c - 13.0 * k, c - 13.0 * k); b.line_to(c + 13.0 * k, c + 13.0 * k);
            b.move_to(c + 13.0 * k, c - 13.0 * k); b.line_to(c - 13.0 * k, c + 13.0 * k);
            if let Some(p) = b.finish() { map.stroke_path(&p, &paint(255, 255, 255, 70), &Stroke { width: 3.0 * k, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None); }
        }
        Center::Brand(label) => {
            // подложка почти прозрачна: надпись не должна бросаться в глаза
            disc(&mut map, &paint(base.0, base.1, base.2, (body as u32 * 40 / 100) as u8));
            // курсор в центре закрыл бы надпись, поэтому она ниже
            text(&mut map, font, label, c, c + 30.0 * k, 13.0 * k, soft(100), 108.0 * k);
        }
        Center::File { name, size } => {
            disc(&mut map, &paint(base.0, base.1, base.2, 238));
            text(&mut map, font, name, c, c - 11.0 * k, 14.0 * k, ink, 108.0 * k);
            text(&mut map, font, &human(*size), c, c + 12.0 * k, 13.0 * k, soft(160), 108.0 * k);
        }
        Center::Shrink { name, old, new, note } => {
            disc(&mut map, &paint(base.0, base.1, base.2, 238));
            text(&mut map, font, name, c, c - 38.0 * k, 11.0 * k, soft(150), 90.0 * k);
            text(&mut map, font, &human(*old), c, c - 21.0 * k, 13.0 * k, [232, 84, 76, 190], 108.0 * k);
            let (main, delta) = match new {
                Some(n) => (format!("≈ {}", human(*n)), format!("{:+.0}%", (*n as f64 / (*old).max(1) as f64 - 1.0) * 100.0)),
                None => ("…".into(), String::new()),
            };
            let green = if palette == 1 { [24, 132, 72, 255] } else { [86, 214, 130, 255] };
            text(&mut map, font, &main, c, c - 1.0 * k, 19.0 * k, green, 112.0 * k);
            text(&mut map, font, &delta, c, c + 18.0 * k, 11.0 * k, soft(140), 100.0 * k);
            text(&mut map, font, note, c, c + 35.0 * k, 11.0 * k, soft(190), 106.0 * k);
        }
    }
    // почти невидимые пиксели: окно ловит курсор и в зазорах, и в пустом центре (нужно только самой программе)
    if k == 1.0 {
        for (i, px) in map.pixels_mut().iter_mut().enumerate() {
            let (x, y) = ((i as u32 % SIZE) as f32 - C, (i as u32 / SIZE) as f32 - C);
            if px.alpha() == 0 && x.hypot(y) <= if arc.is_some() { 234.0 } else { 156.0 } { *px = PremultipliedColorU8::from_rgba(0, 0, 0, 1).expect("alpha"); }
        }
    }
    map
}

/// плитка сектора: от центра её края отстоят на h (до раздувания контуром), поэтому зазор между плитками везде одинаков
fn tile_path(from: f32, to: f32, inner: f32, outer: f32, h: f32) -> Option<Path> {
    let offset = |r: f32| (h / r).clamp(0.0, 1.0).asin().to_degrees();
    let mut b = PathBuilder::new();
    let side = 10;
    let mut first = true;
    let mut go = |b: &mut PathBuilder, deg: f32, r: f32| { let (x, y) = polar(deg, r); if first { b.move_to(x, y); first = false; } else { b.line_to(x, y); } };
    // наружная дуга, правый край вниз, внутренняя дуга, левый край вверх
    let arc = |from_deg: f32, to_deg: f32| (0..=12).map(move |i| from_deg + (to_deg - from_deg) * i as f32 / 12.0);
    for deg in arc(from + offset(outer), to - offset(outer)) { go(&mut b, deg, outer); }
    for i in 1..=side { let r = outer + (inner - outer) * i as f32 / side as f32; go(&mut b, to - offset(r), r); }
    for deg in arc(to - offset(inner), from + offset(inner)) { go(&mut b, deg, inner); }
    for i in 1..side { let r = inner + (outer - inner) * i as f32 / side as f32; go(&mut b, from + offset(r), r); }
    b.close();
    b.finish()
}

/// «Жидкое»: куда сейчас натекла капля (градусы головы и хвоста) и насколько она набрала объём
static DROP: std::sync::Mutex<Option<[f32; 6]>> = std::sync::Mutex::new(None);

/// шаг течения: голова быстро тянется к выбранному сектору, хвост отстаёт, отчего капля вытягивается
/// bubble - выбранный кружок подменю (смещение от центра): капля вытягивается к нему
pub fn flow(target: Option<f32>, bubble: Option<(f32, f32)>, dt: f32) {
    let mut g = DROP.lock().unwrap_or_else(|e| e.into_inner());
    let Some(to) = target else {
        if let Some(d) = g.as_mut() { d[2] -= dt / 0.16; if d[2] <= 0.0 { *g = None; } }
        return;
    };
    let d = g.get_or_insert([to, to, 0.0, 0.0, 0.0, 0.0]);
    let toward = |from: f32, rate: f32| from + ((to - from + 540.0).rem_euclid(360.0) - 180.0) * (1.0 - (-rate * dt).exp());
    (d[0], d[1], d[2]) = (toward(d[0], 22.0), toward(d[1], 9.0), (d[2] + dt / 0.2).min(1.0));
    match bubble {
        Some((x, y)) => {
            // первый раз струя выходит из самой капли, дальше перетекает от кружка к кружку
            if d[5] <= 0.0 { let a = d[0].to_radians(); (d[3], d[4]) = (150.0 * a.cos(), 150.0 * a.sin()); }
            let step = 1.0 - (-18.0 * dt).exp();
            (d[3], d[4], d[5]) = (d[3] + (x - d[3]) * step, d[4] + (y - d[4]) * step, (d[5] + dt / 0.18).min(1.0));
        }
        None => d[5] = (d[5] - dt / 0.14).max(0.0),
    }
}

/// матовый диск и капля из него одним телом: расстояния до кругов сглаженно объединяются, поэтому перемычка тянется как жидкость
fn liquid(map: &mut Pixmap, drop: Option<[f32; 6]>, base: (u8, u8, u8), accent: (u8, u8, u8), body: u8) {
    let k = k();
    let c = C * k;
    let smin = |a: f32, b: f32, r: f32| { let h = (0.5 + 0.5 * (b - a) / r).clamp(0.0, 1.0); b + (a - b) * h - r * h * (1.0 - h) };
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    // круги капли: (x, y, радиус) от центра
    let mut blobs: Vec<(f32, f32, f32)> = Vec::new();
    // где горит цвет: на выбранном пункте и, если открыто подменю, на конце струи
    let (mut lit, mut tip) = ((0.0, 0.0), (0.0, 0.0));
    if let Some([head, tail, amount, bx, by, reach]) = drop {
        let e = 1.0 - (1.0 - amount).powi(3);
        let at = |deg: f32, r: f32| (r * k * deg.to_radians().cos(), r * k * deg.to_radians().sin());
        for (deg, r, size) in [(head, 134.0, 30.0), (head, 152.0, 27.0), (head, 168.0, 17.0), (tail, 140.0, 22.0)] {
            let (x, y) = at(deg, mix(120.0, r, e));
            blobs.push((x, y, size * k * e));
        }
        lit = at(head, 122.0);
        tip = at(head, 150.0);
        // струя к выбранному кружку подменю: цепочка кругов от капли до него
        if reach > 0.0 {
            let (from, to) = (tip, (bx * k, by * k));
            for i in 1..=8 {
                let f = i as f32 / 8.0 * reach;
                blobs.push((mix(from.0, to.0, f), mix(from.1, to.1, f), mix(19.0, 13.0, f) * k));
            }
            tip = (mix(from.0, to.0, reach), mix(from.1, to.1, reach));
        }
    }
    let amount = drop.map_or(0.0, |d| d[2]);
    let (w, h) = (map.width() as usize, map.height() as usize);
    let pixels = map.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let from_center = dx.hypot(dy);
            if from_center > 240.0 * k || from_center < 65.0 * k { continue; }
            let mut d = from_center - 154.0 * k;
            for b in &blobs { d = smin(d, (dx - b.0).hypot(dy - b.1) - b.2, 24.0 * k); }
            let hole = (from_center - 66.0 * k + 0.5).clamp(0.0, 1.0);
            let cover = (0.5 - d).clamp(0.0, 1.0) * hole;
            if cover <= 0.0 {
                // мягкая тень по форме всего тела
                let shade = (1.0 - d / (9.0 * k)).clamp(0.0, 1.0);
                if shade > 0.0 && d > 0.0 { if let Some(p) = tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, (50.0 * shade * shade * hole) as u8) { pixels[y * w + x] = p; } }
                continue;
            }
            // свет сверху слева, тёмный низ
            let light = (-(dx + dy) / (300.0 * k)).clamp(-0.5, 0.5);
            let mut rgb = [base.0, base.1, base.2].map(|v| { let v = v as f32; if light > 0.0 { mix(v, 255.0, light * 0.22) } else { v * (1.0 + light * 0.22) } });
            let mut alpha = body as f32 * 0.9;
            if amount > 0.0 {
                // цвет наливается от центра диска к кончику капли: акцент, ближе к краю - с розовым отливом
                let glow = |p: (f32, f32), r: f32| (1.0 - (dx - p.0).hypot(dy - p.1) / (r * k)).clamp(0.0, 1.0);
                let near = (glow(lit, 100.0) * 1.35).max(glow(tip, 70.0)).min(1.0);
                let t = near * near * (3.0 - 2.0 * near) * amount;
                let out = ((from_center - 130.0 * k) / (50.0 * k)).clamp(0.0, 1.0);
                let tint = [mix(accent.0 as f32, 245.0, out * 0.5), mix(accent.1 as f32, 117.0, out * 0.5), mix(accent.2 as f32, 194.0, out * 0.5)];
                for i in 0..3 { rgb[i] = mix(rgb[i], tint[i], t * 0.92); }
                alpha = mix(alpha, 250.0, t);
            }
            // блик по краю поверхности
            let rim = (1.0 - (d + 1.4 * k).abs() / (1.4 * k)).clamp(0.0, 1.0);
            for v in &mut rgb { *v = mix(*v, 255.0, rim * 0.22); }
            let a = alpha.min(255.0) * cover / 255.0;
            if let Some(p) = tiny_skia::PremultipliedColorU8::from_rgba((rgb[0] * a) as u8, (rgb[1] * a) as u8, (rgb[2] * a) as u8, (255.0 * a) as u8) { pixels[y * w + x] = p; }
        }
    }
}

/// остальные стили кольца: геометрия попадания та же (секторы по углам, радиусы 66..156), меняется только вид
#[allow(clippy::too_many_arguments)]
fn sectors_alt(map: &mut Pixmap, font: &FontVec, labels: &[&str], icons: &[&str], marks: &[bool], pop: f32, hover: Option<usize>, style: usize, palette: usize, base: (u8, u8, u8), ink: [u8; 4], accent: (u8, u8, u8), body: u8) {
    let k = k();
    let c = C * k;
    let n = labels.len().max(1);
    let step = 360.0 / n as f32;
    let ease = 1.0 - (1.0 - pop).powi(3);
    let px = (if n > 7 { 13.0 } else { 15.0 }) * k;
    let dark = [24u8, 14, 4, 255];
    let acc = |a: u8| paint(accent.0, accent.1, accent.2, a);
    let tint = |a: u8| paint(base.0, base.1, base.2, a);
    let circle = |map: &mut Pixmap, x: f32, y: f32, r: f32, p: &Paint| if let Some(s) = PathBuilder::from_circle(x, y, r) { map.fill_path(&s, p, FillRule::Winding, Transform::identity(), None); };
    let ring_path = || {
        let mut b = PathBuilder::new();
        if let Some(o) = PathBuilder::from_circle(c, c, 156.0 * k) { b.push_path(&o); }
        if let Some(i) = PathBuilder::from_circle(c, c, 66.0 * k) { b.push_path(&i); }
        b.finish()
    };
    let glow_paint = |top: u8| {
        let mut g = Paint::default();
        g.anti_alias = true;
        if let Some(s) = LinearGradient::new(Point::from_xy(c, c - 160.0 * k), Point::from_xy(c, c + 160.0 * k),
            vec![GradientStop::new(0.0, Color::from_rgba8(255, 255, 255, top)), GradientStop::new(1.0, Color::from_rgba8(0, 0, 0, 38))], SpreadMode::Pad, Transform::identity()) { g.shader = s; }
        g
    };
    match style {
        // орбита: каждый пункт - отдельный шарик вокруг центрального
        1 => {
            for (i, label) in labels.iter().enumerate() {
                let mid = -90.0 + step * i as f32;
                let hot = hover == Some(i);
                let (x, y) = polar(mid, 111.0);
                let r = (if hot { 27.0 + 6.0 * ease } else { 27.0 }) * k;
                for j in 0..4 { circle(map, x, y + 3.0 * k, r + 2.0 * j as f32 * k, &paint(0, 0, 0, 30 - j * 7)); }
                if hot {
                    if let Some(g) = RadialGradient::new(Point::from_xy(x, y), Point::from_xy(x, y), r * 2.2,
                        vec![GradientStop::new(0.0, Color::from_rgba8(accent.0, accent.1, accent.2, 150)), GradientStop::new(1.0, Color::from_rgba8(accent.0, accent.1, accent.2, 0))], SpreadMode::Pad, Transform::identity()) {
                        let mut p = Paint::default(); p.shader = g; p.anti_alias = true;
                        circle(map, x, y, r * 2.2, &p);
                    }
                }
                circle(map, x, y, r, &if hot { acc(255) } else { tint(body.max(215)) });
                if let Some(rim) = PathBuilder::from_circle(x, y, r) { map.stroke_path(&rim, &paint(255, 255, 255, if hot { 90 } else { 34 }), &Stroke { width: 1.2 * k, ..Stroke::default() }, Transform::identity(), None); }
                crate::icons::draw(map, icons.get(i).copied().unwrap_or(""), x, y, (if hot { 1.05 + 0.1 * ease } else { 0.95 }) * k, if hot { dark } else { ink });
                if hot {
                    // подпись выбранного шарика на отдельной плашке
                    let w = ((label.chars().count() as f32 * 7.6 + 24.0) * k).min(150.0 * k);
                    let (px0, py0) = (x - w / 2.0, y + r + 6.0 * k);
                    if let Some(pill) = crate::editor::rrect(px0, py0, w, 22.0 * k, 11.0 * k) { map.fill_path(&pill, &tint(244), FillRule::Winding, Transform::identity(), None); }
                    text(map, font, label, x, py0 + 11.0 * k, 13.0 * k, ink, w - 8.0 * k);
                }
                if marks.get(i) == Some(&true) { check(map, x + 22.0 * k, y - 22.0 * k, accent, ink); }
            }
        }
        // стекло: скруглённые плитки с ровными зазорами, на отдельном слое, чтобы полупрозрачность не накладывалась дважды
        2 => {
            let rr = 9.0 * k;
            let wide = Stroke { width: 2.0 * rr, line_join: LineJoin::Round, ..Stroke::default() };
            let Some(mut layer) = Pixmap::new(map.width(), map.height()) else { return };
            let Some(mut shade) = Pixmap::new(map.width(), map.height()) else { return };
            let opaque = |p: (u8, u8, u8)| paint(p.0, p.1, p.2, 255);
            let g = glow_paint(if palette == 4 { 10 } else { 34 });
            for (i, _) in labels.iter().enumerate() {
                let mid = -90.0 + step * i as f32;
                let hot = hover == Some(i);
                let lift = if hot { 8.0 * ease } else { 0.0 };
                let Some(tile) = tile_path(mid - step / 2.0, mid + step / 2.0, 66.0 + 9.0, 156.0 + lift - 9.0, 2.0 + 9.0) else { continue };
                let down = Transform::from_translate(0.0, 2.5 * k);
                shade.fill_path(&tile, &paint(0, 0, 0, 255), FillRule::Winding, down, None);
                shade.stroke_path(&tile, &paint(0, 0, 0, 255), &wide, down, None);
                let color = if hot { opaque(accent) } else { opaque(base) };
                layer.fill_path(&tile, &color, FillRule::Winding, Transform::identity(), None);
                layer.stroke_path(&tile, &color, &wide, Transform::identity(), None);
            }
            // свет сверху вниз кладётся один раз и только на плитки (SourceAtop), иначе в местах наложения контура на заливку проступал бы второй слой
            let mut lit = g.clone();
            lit.blend_mode = BlendMode::SourceAtop;
            if let Some(full) = Rect::from_xywh(0.0, 0.0, layer.width() as f32, layer.height() as f32) { layer.fill_rect(full, &lit, Transform::identity(), None); }
            let faint = |o: f32| PixmapPaint { opacity: o, ..PixmapPaint::default() };
            map.draw_pixmap(0, 0, shade.as_ref(), &faint(0.24), Transform::identity(), None);
            // выбранная плитка непрозрачна, остальные просвечивают по материалу
            map.draw_pixmap(0, 0, layer.as_ref(), &faint((body as f32 / 255.0 * 0.86).max(0.55)), Transform::identity(), None);
            if let Some(h) = hover.filter(|h| *h < labels.len()) {
                let mid = -90.0 + step * h as f32;
                let lift = 8.0 * ease;
                if let (Some(tile), Some(mut hot_layer)) = (tile_path(mid - step / 2.0, mid + step / 2.0, 66.0 + 9.0, 156.0 + lift - 9.0, 2.0 + 9.0), Pixmap::new(map.width(), map.height())) {
                    hot_layer.fill_path(&tile, &acc(255), FillRule::Winding, Transform::identity(), None);
                    hot_layer.stroke_path(&tile, &acc(255), &wide, Transform::identity(), None);
                    let mut lit = glow_paint(34);
                    lit.blend_mode = BlendMode::SourceAtop;
                    if let Some(full) = Rect::from_xywh(0.0, 0.0, hot_layer.width() as f32, hot_layer.height() as f32) { hot_layer.fill_rect(full, &lit, Transform::identity(), None); }
                    map.draw_pixmap(0, 0, hot_layer.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                }
            }
            for (i, label) in labels.iter().enumerate() {
                let mid = -90.0 + step * i as f32;
                let hot = hover == Some(i);
                let lift = if hot { 8.0 * ease } else { 0.0 };
                let (x, y) = polar(mid, 111.0 + lift / 2.0);
                let color = if hot { dark } else { ink };
                crate::icons::draw(map, icons.get(i).copied().unwrap_or(""), x, y - 10.0 * k, 1.1 * k, color);
                text(map, font, label, x, y + 14.0 * k, px, color, 84.0 * k);
                if marks.get(i) == Some(&true) { check(map, x + 34.0 * k, y - 24.0 * k, accent, ink); }
            }
        }
        // жидкое: тело с каплей, тонкие границы секторов, значок выбранного белый
        3 => {
            let drop = *DROP.lock().unwrap_or_else(|e| e.into_inner());
            // без течения (картинки для проверки) капля сразу стоит у выбранного сектора
            let drop = drop.or_else(|| hover.map(|h| { let a = -90.0 + step * h as f32; [a, a, ease, 0.0, 0.0, 0.0] }));
            liquid(map, drop, base, accent, body);
            for (i, label) in labels.iter().enumerate() {
                let mid = -90.0 + step * i as f32;
                let hot = hover == Some(i);
                let mut b = PathBuilder::new();
                let (x0, y0) = polar(mid + step / 2.0, 72.0); b.move_to(x0, y0);
                let (x1, y1) = polar(mid + step / 2.0, 148.0); b.line_to(x1, y1);
                if let Some(p) = b.finish() { map.stroke_path(&p, &paint(ink[0], ink[1], ink[2], 26), &Stroke { width: 1.0 * k, ..Stroke::default() }, Transform::identity(), None); }
                let (x, y) = polar(mid, if hot { 111.0 + 8.0 * ease } else { 111.0 });
                let color = if hot { [255, 255, 255, 255] } else { ink };
                crate::icons::draw(map, icons.get(i).copied().unwrap_or(""), x, y - 10.0 * k, if hot { 1.1 + 0.15 * ease } else { 1.1 } * k, color);
                text(map, font, label, x, y + 16.0 * k, px, color, 84.0 * k);
                if marks.get(i) == Some(&true) { check(map, x + 34.0 * k, y - 24.0 * k, accent, ink); }
            }
        }
        // моно: сплошной матовый диск
        _ => {
            let Some(disc) = ring_path() else { return };
            for j in 0..7 { if let Some(s) = PathBuilder::from_circle(c, c + 2.0 * k, (156.0 + j as f32) * k) { map.stroke_path(&s, &paint(0, 0, 0, 34 - j as u8 * 5), &Stroke { width: 1.5 * k, ..Stroke::default() }, Transform::identity(), None); } }
            map.fill_path(&disc, &tint((body as u32 * 92 / 100) as u8), FillRule::EvenOdd, Transform::identity(), None);
            map.fill_path(&disc, &glow_paint(14), FillRule::EvenOdd, Transform::identity(), None);
            for (r, a) in [(156.0, 34), (66.0, 26)] {
                if let Some(s) = PathBuilder::from_circle(c, c, r * k) { map.stroke_path(&s, &paint(255, 255, 255, a), &Stroke { width: 1.3 * k, ..Stroke::default() }, Transform::identity(), None); }
            }
            for (i, label) in labels.iter().enumerate() {
                let mid = -90.0 + step * i as f32;
                let hot = hover == Some(i);
                if hot {
                    // вокруг выбранного значка загораются метки по краю диска
                    for d in [-12.0f32, -6.0, 0.0, 6.0, 12.0] {
                        let (ax, ay) = polar(mid + d, 142.0);
                        let (bx, by) = polar(mid + d, 153.0);
                        let mut t = PathBuilder::new();
                        t.move_to(ax, ay); t.line_to(bx, by);
                        if let Some(p) = t.finish() { map.stroke_path(&p, &acc((255.0 - d.abs() * 12.0) as u8), &Stroke { width: 2.0 * k, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None); }
                    }
                }
                let (x, y) = polar(mid, 111.0);
                let color = if hot { [accent.0, accent.1, accent.2, 255] } else { ink };
                if !hot { crate::icons::draw(map, icons.get(i).copied().unwrap_or(""), x, y, 1.2 * k, color); }
                else {
                    crate::icons::draw(map, icons.get(i).copied().unwrap_or(""), x, y - 10.0 * k, 1.35 * k, color);
                    text(map, font, label, x, y + 16.0 * k, px, color, 84.0 * k);
                }
                if marks.get(i) == Some(&true) { check(map, x + 34.0 * k, y - 24.0 * k, accent, ink); }
            }
            // мелкая шкала по краю диска
            for j in 0..60 {
                let deg = j as f32 * 6.0;
                let (ax, ay) = polar(deg, 150.0);
                let (bx, by) = polar(deg, 153.5);
                let mut t = PathBuilder::new();
                t.move_to(ax, ay); t.line_to(bx, by);
                if let Some(p) = t.finish() { map.stroke_path(&p, &paint(255, 255, 255, 36), &Stroke { width: 1.0 * k, ..Stroke::default() }, Transform::identity(), None); }
            }
        }
    }
}

/// кружки подменю: выезжают по очереди с лёгким перелётом (t растёт) и так же втягиваются обратно (t падает)
fn bubbles(map: &mut Pixmap, font: &FontVec, arc: &Arc, base: (u8, u8, u8), ink: [u8; 4], accent: (u8, u8, u8)) {
    let k = k();
    let n = arc.labels.len();
    for (i, label) in arc.labels.iter().enumerate() {
        // кружки выезжают по очереди, с лёгким перелётом
        let t = (arc.t * 1.6 - i as f32 * 0.09).clamp(0.0, 1.0);
        if t == 0.0 { continue; }
        let back = 1.0 + 2.2 * (t - 1.0).powi(3) + 1.2 * (t - 1.0).powi(2);
        let (dx, dy) = crate::photo::bubble(arc.mid as f64, i, n, back as f64);
        let (x, y) = (C * k + dx as f32 * k, C * k + dy as f32 * k);
        let hot = arc.hover == Some(i);
        let fill = if hot { paint(accent.0, accent.1, accent.2, 255) } else { paint(base.0, base.1, base.2, 242) };
        // связь с основным кольцом; в «Жидком» вместо полос к выбранному кружку тянется сама капля
        if STYLE.load(std::sync::atomic::Ordering::Relaxed) != 3 {
        let mut b = PathBuilder::new();
        let (sx, sy) = polar(arc.mid + (dy.atan2(dx).to_degrees() as f32 - arc.mid + 540.0).rem_euclid(360.0) * 0.5 - 90.0, 155.0);
        b.move_to(sx, sy); b.line_to(x, y);
        if let Some(p) = b.finish() { map.stroke_path(&p, &paint(accent.0, accent.1, accent.2, if hot { 255 } else { 130 }), &Stroke { width: (if hot { 6.0 } else { 3.0 }) * k, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None); }
        }
        // кружок вырастает из точки, а не возникает сразу готовым (и так же исчезает при втягивании)
        let grow = (t / 0.2).min(1.0);
        if let Some(c) = PathBuilder::from_circle(x, y, 35.0 * k * t.max(0.3) * grow) { map.fill_path(&c, &fill, FillRule::Winding, Transform::identity(), None); }
        // значок и подпись проявляются плавно, а не включаются разом
        let shown = ((t - 0.45) / 0.3).clamp(0.0, 1.0);
        if shown > 0.0 {
            let mut color = if hot { [24, 14, 4, 255] } else { ink };
            color[3] = (color[3] as f32 * shown) as u8;
            crate::icons::draw(map, arc.icons.get(i).copied().unwrap_or(""), x, y - 7.0 * k, 0.85 * k, color);
            text(map, font, label, x, y + 13.0 * k, 12.0 * k, color, 66.0 * k);
            if arc.marks.get(i) == Some(&true) { check(map, x + 26.0 * k, y - 26.0 * k, accent, ink); }
        }
    }
}


/// стопка уведомлений: карточки по 84 px, новые снизу; busy - идёт обработка
pub const CARD: u32 = 96;

/// кнопки карточки-вопроса: левый край и ширина; по высоте они занимают 58..88 карточки
pub const TOAST_BTN: [(f32, f32); 3] = [(16.0, 108.0), (132.0, 108.0), (248.0, 56.0)];

/// cards: заголовок, строка, идёт ли обработка, доля готовности для полосы (только у самых долгих работ), кнопки (у вопросов)
pub fn toasts(font: &FontVec, cards: &[(String, String, bool, Option<f32>, Vec<String>)], palette: usize, accent: (u8, u8, u8), phase: f32) -> Pixmap {
    let mut map = Pixmap::new(320, CARD * cards.len().max(1) as u32).expect("pixmap");
    let (base, ink) = colors(palette);
    for (i, (title, line, busy, bar, buttons)) in cards.iter().enumerate() {
        let y = CARD as f32 * i as f32;
        let mut fill = |x, yy, w, h, p: Paint| if let Some(r) = Rect::from_xywh(x, yy, w, h) { map.fill_rect(r, &p, Transform::identity(), None) };
        fill(0.0, y, 320.0, CARD as f32 - 2.0, paint(base.0, base.1, base.2, 205));
        let pulse = if *busy { (128.0 + 127.0 * phase.sin()) as u8 } else { 255 };
        fill(0.0, y, 5.0, CARD as f32 - 2.0, paint(accent.0, accent.1, accent.2, pulse));
        if buttons.is_empty() {
            text(&mut map, font, title, 160.0, y + 36.0, 20.0, ink, 250.0);
            text(&mut map, font, line, 160.0, y + 70.0, 15.0, [ink[0], ink[1], ink[2], 185], 296.0);
        } else {
            // вопрос: заголовок и строка выше, под ними ряд кнопок
            text(&mut map, font, title, 160.0, y + 20.0, 18.0, ink, 270.0);
            text(&mut map, font, line, 160.0, y + 42.0, 14.0, [ink[0], ink[1], ink[2], 185], 296.0);
            for (k, label) in buttons.iter().enumerate().take(3) {
                let (bx, bw) = TOAST_BTN[k];
                let (bg, fg) = if k == 0 { (paint(accent.0, accent.1, accent.2, 255), [24, 14, 4, 255]) } else { (paint(ink[0], ink[1], ink[2], 34), ink) };
                if let Some(shape) = crate::editor::rrect(bx, y + 58.0, bw, 30.0, 9.0) { map.fill_path(&shape, &bg, FillRule::Winding, Transform::identity(), None); }
                text(&mut map, font, label, bx + bw / 2.0, y + 73.0, 15.0, fg, bw - 8.0);
            }
        }
        text(&mut map, font, "×", 302.0, y + 20.0, 20.0, ink, 24.0);
        if let Some(done) = bar {
            let (x0, wide, by) = (16.0, 288.0, y + CARD as f32 - 14.0);
            let mut rect = |x: f32, w: f32, p: Paint| if let Some(r) = Rect::from_xywh(x, by, w.max(1.0), 5.0) { map.fill_rect(r, &p, Transform::identity(), None) };
            rect(x0, wide, paint(ink[0], ink[1], ink[2], 55));
            rect(x0, wide * done.clamp(0.0, 1.0), paint(accent.0, accent.1, accent.2, 255));
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    /// три стиля кольца рядом
    #[test]
    fn preview_styles() {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        let items = crate::items::ring(0, &[], "png", false, 1);
        let key = |i: &crate::items::Item| if i.label == crate::items::t("Файл") { "file" } else if i.label == crate::items::t("Ещё") { "more" } else if i.act.is_empty() { i.sub.first().map_or("", |s| s.act) } else { i.act };
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        let icons: Vec<&str> = items.iter().map(|i| key(i)).collect();
        let mut sheet = Pixmap::new(SIZE * 5, SIZE).unwrap();
        for style in 0..5usize {
            STYLE.store(style, std::sync::atomic::Ordering::Relaxed);
            let one = ring(&font, &labels, &icons, &vec![false; labels.len()], 1.0, Some(1), None, None, &Center::File { name: "photo.png".into(), size: 154_624 }, 4, (127, 10, 253), 238);
            sheet.draw_pixmap((style as u32 * SIZE) as i32, 0, one.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        STYLE.store(0, std::sync::atomic::Ordering::Relaxed);
        sheet.save_png("/tmp/preview_styles.png").unwrap();
    }


    /// картинки для README: кольцо в высоком разрешении (ALTRING_DOCS=папка cargo test docs_images)
    #[test]
    fn docs_images() {
        let Ok(dir) = std::env::var("ALTRING_DOCS") else { return };
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/google-fonts/ofl/opensans/OpenSans[wdth,wght].ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        for (lang, name) in [(0usize, "ru"), (1, "en")] {
            crate::items::LANG.store(lang, std::sync::atomic::Ordering::Relaxed);
            let items = crate::items::ring(0, &[], "png", false, 1);
            let key = |i: &crate::items::Item| if i.label == crate::items::t("Файл") { "file" } else if i.label == crate::items::t("Ещё") { "more" } else if i.act.is_empty() { i.sub.first().map_or("", |s| s.act) } else { i.act };
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
            let icons: Vec<&str> = items.iter().map(|i| key(i)).collect();
            let center = Center::File { name: "photo.png".into(), size: 154_624 };
            for (file, k) in [("photo", 1.938f32), ("photo-hero", 1.526)] {
                let map = with_scale(k, || ring(&font, &labels, &icons, &vec![false; labels.len()], 1.0, Some(1), None, None, &center, 4, (127, 10, 253), 238));
                map.save_png(format!("{dir}/{file}-{name}.png")).unwrap();
            }
            // быстрое кольцо: семь секторов, выбрана «Утилиты»
            let quick = crate::items::quick();
            let labels: Vec<&str> = quick.iter().map(|i| i.label.as_str()).collect();
            let icons: Vec<&str> = quick.iter().map(|i| match i.label.as_str() { l if l == crate::items::t("Утилиты") => "more", l if l == crate::items::t("Тема") => "t5", l if l == crate::items::t("Цвет") => "a4", l if l == crate::items::t("Материал") => "m0", l if l == crate::items::t("Стиль") => "s0", _ => if i.act.is_empty() { i.sub.first().map_or("", |s| s.act) } else { i.act } }).collect();
            let hot = labels.iter().position(|l| *l == crate::items::t("Утилиты"));
            let brand = Center::Brand(format!("AltRing v{}", env!("CARGO_PKG_VERSION")));
            for (file, k) in [("quick", 1.938f32), ("quick-hero", 1.526)] {
                let map = with_scale(k, || ring(&font, &labels, &icons, &vec![false; labels.len()], 1.0, hot, None, None, &brand, 4, (127, 10, 253), 238));
                map.save_png(format!("{dir}/{file}-{name}.png")).unwrap();
            }
        }
        crate::items::LANG.store(0, std::sync::atomic::Ordering::Relaxed);
    }


    /// кольцо для фото целиком: девять секторов, открыта «Рамка»
    #[test]
    fn preview_photo_ring() {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        let items = crate::items::ring(0, &[], "png", false, 1);
        let key = |i: &crate::items::Item| if i.label == crate::items::t("Файл") { "file" } else if i.label == crate::items::t("Ещё") { "more" } else if i.act.is_empty() { i.sub.first().map_or("", |s| s.act) } else { i.act };
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        let icons: Vec<&str> = items.iter().map(|i| key(i)).collect();
        let open = items.iter().position(|i| i.label == "Рамка").unwrap();
        let sub = &items[open].sub;
        let (sl, si): (Vec<&str>, Vec<&str>) = (sub.iter().map(|i| i.label.as_str()).collect(), sub.iter().map(|i| i.act).collect());
        let marks = vec![false; sub.len()];
        let arc = Arc { mid: -90.0 + 360.0 / items.len() as f32 * open as f32, labels: &sl, hover: Some(1), t: 1.0, icons: &si, marks: &marks };
        let center = Center::Shrink { name: "screenshot.png".into(), old: 154_624, new: Some(61_000), note: "1920×1080".into() };
        ring(&font, &labels, &icons, &vec![false; labels.len()], 1.0, Some(open), Some(arc), None, &center, 4, (240, 122, 28), 238).save_png("/tmp/preview_ring_photo.png").unwrap();
    }


    #[test]
    fn preview_toast_progress() {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        let cards = vec![("42% · осталось 1:25".to_string(), "daisies.mov".to_string(), true, Some(0.42), vec![]), ("Готово".to_string(), "daisies_small.mp4".to_string(), false, None, vec![]), ("Обновление v1.2.0".to_string(), "Установить сейчас?".to_string(), false, None, vec!["Да".to_string(), "Нет".to_string(), "…".to_string()])];
        toasts(&font, &cards, 4, (240, 122, 28), 1.0).save_png("/tmp/preview_toast.png").unwrap();
    }

    #[test]
    fn preview() {
        assert_eq!(human(2_621_440), "2.5 МБ");
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        let labels = ["Формат", "Сжать", "Размер", "Повернуть", "В PDF", "Ещё"];
        let more = ["ZIP", "Дубль", "Путь", "Имя", "Копия в…", "Перенести", "В PDF"];
        let mut sheet = Pixmap::new(SIZE * 2, SIZE).unwrap();
        sheet.fill(Color::from_rgba8(90, 120, 150, 255));
        let shrink = Center::Shrink { name: "Just_toothless.png".into(), old: 154_624, new: Some(61_000), note: "800×600→400×300".into() };
        let states = [(Some(3), None, shrink), (None, Some(Arc { mid: -150.0, labels: &more, hover: Some(4), t: 1.0, icons: &["zip", "dup", "path", "name", "copyto", "move", "pdf"], marks: &[false, false, true, false, false, false, false] }), Center::File { name: "a.png".into(), size: 154_624 })];
        for (i, (hover, arc, center)) in states.into_iter().enumerate() {
            let one = ring(&font, &labels, &["jpg", "shrink", "75", "rot", "pdf", "zip"], &[false, true, false, false, false, false], 1.0, hover, arc, None, &center, i, (240, 122, 28), if i == 0 { 150 } else { 238 });
            sheet.draw_pixmap((i as u32 * SIZE) as i32, 0, one.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        sheet.save_png("/tmp/preview.png").unwrap();
    }

    #[test]
    fn preview_icons() {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        let sets: [(&[&str], &[&str]); 3] = [
            (&["Ч/Б", "Тёплый", "Холодный", "Сепия", "Негатив", "Контраст", "Ярче"], &["f_bw", "f_warm", "f_cool", "f_sepia", "f_inv", "f_con", "f_bri"]),
            (&["Системная", "Тёмная", "Светлая", "Полночь", "Графит", "Оникс"], &["t0", "t1", "t2", "t3", "t4", "t5"]),
            (&["Оранж.", "Синий", "Зелёный", "Розовый", "Фиолет.", "Бирюз.", "Красный", "Свой…"], &["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7"]),
        ];
        let mut sheet = Pixmap::new(SIZE * 5, SIZE).unwrap();
        sheet.fill(Color::from_rgba8(60, 70, 90, 255));
        for (i, (labels, icons)) in sets.iter().enumerate() {
            let arc = Arc { mid: -90.0, labels, hover: Some(1), t: 1.0, icons, marks: &[false, true] };
            let one = ring(&font, &["Фильтр", "Тема", "Цвет"], &["f_bw", "t1", "a0"], &[], 1.0, Some(i), Some(arc), None, &Center::Empty, [4, 2, 4][i], (240, 122, 28), 150);
            sheet.draw_pixmap((i as u32 * SIZE) as i32, 0, one.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        sheet.save_png("/tmp/preview_icons.png").unwrap();
    }

    #[test]
    fn preview_quick() {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        let mut sheet = Pixmap::new(SIZE * 5, SIZE).unwrap();
        let mut bg = Pixmap::new(SIZE * 5, SIZE).unwrap();
        bg.fill(Color::from_rgba8(200, 210, 230, 255));
        sheet.draw_pixmap(0, 0, bg.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        for (i, (palette, body)) in [(4usize, 150u8), (4, 80), (3, 150)].into_iter().enumerate() {
            let arc = Arc { mid: 90.0, labels: &["Плотный", "Стекло", "Прозрачный"], hover: Some(1), t: 1.0, icons: &["m0", "m1", "m2"], marks: &[false, true, false] };
            let one = ring(&font, &["Не спать", "Музыка", "Утилиты", "Тема", "Цвет", "Материал"], &["awake", "play", "more", "t5", "a1", "m1"], &[], 1.0, Some(5), Some(arc), None, &Center::Brand("AltRing v0.6.0".into()), palette, (240, 122, 28), body);
            sheet.draw_pixmap((i as u32 * SIZE) as i32, 0, one.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        sheet.save_png("/tmp/preview_quick.png").unwrap();
    }

    #[test]
    fn preview_swap() {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        let (labels, icons) = (["Не спать", "Музыка", "Утилиты", "Тема", "Цвет", "Материал"], ["awake", "play", "more", "t5", "a1", "m1"]);
        let theme = ["Системная", "Тёмная", "Светлая", "Полночь", "Графит", "Оникс"];
        let theme_icons = ["t0", "t1", "t2", "t3", "t4", "t5"];
        let mat = ["Плотный", "Стекло", "Лёгкий"];
        let mat_icons = ["m0", "m1", "m2"];
        // кадры: рост 0.15, 0.35, 0.7 и переключение (старые втягиваются 0.6 / 0.25, новые растут 0.15 / 0.5)
        let frames: [(Option<(f32, usize)>, Option<(f32, usize)>); 6] = [
            (Some((0.15, 3)), None), (Some((0.35, 3)), None), (Some((0.7, 3)), None),
            (Some((0.15, 5)), Some((0.6, 3))), (Some((0.5, 5)), Some((0.25, 3))), (Some((1.0, 5)), None)];
        let mut sheet = Pixmap::new(SIZE * 3, SIZE * 2).unwrap();
        sheet.fill(Color::from_rgba8(200, 210, 230, 255));
        for (n, (now, old)) in frames.into_iter().enumerate() {
            let pick = |(t, k): (f32, usize)| if k == 3 { Arc { mid: 90.0, labels: &theme, hover: None, t, icons: &theme_icons, marks: &[] } } else { Arc { mid: 150.0, labels: &mat, hover: None, t, icons: &mat_icons, marks: &[] } };
            let one = ring(&font, &labels, &icons, &[], 1.0, Some(now.map_or(3, |x| x.1)), now.map(pick), old.map(pick), &Center::Brand("AltRing".into()), 4, (240, 122, 28), 150);
            sheet.draw_pixmap(((n % 3) as u32 * SIZE) as i32, ((n / 3) as u32 * SIZE) as i32, one.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        sheet.save_png("/tmp/preview_swap.png").unwrap();
    }

    #[test]
    fn drop_flows_the_short_way_and_fades() {
        flow(None, None, 1.0);
        flow(Some(170.0), None, 0.016);
        flow(Some(-170.0), None, 0.03);
        let d = DROP.lock().unwrap().unwrap();
        assert!(d[0] > 170.0 && d[0] < 190.0 && d[1] < d[0], "короткий путь, хвост отстаёт: {d:?}");
        for _ in 0..40 { flow(Some(-170.0), Some((-210.0, 30.0)), 0.016); }
        let d = DROP.lock().unwrap().unwrap();
        assert!((d[3] + 210.0).abs() < 1.0 && d[5] == 1.0, "струя дошла до кружка: {d:?}");
        flow(None, None, 1.0);
        assert!(DROP.lock().unwrap().is_none());
    }

    #[test]
    fn preview_liquid_submenu() {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        let labels = ["Формат", "Сжать", "Размер", "Кадр", "Повернуть", "Фильтр", "Рамка", "Файл", "Ещё"];
        let subs = ["75%", "50%", "25%"];
        STYLE.store(3, std::sync::atomic::Ordering::Relaxed);
        let mid = -90.0 + 40.0 * 2.0;
        let (x, y) = crate::photo::bubble(mid as f64, 2, 3, 1.0);
        for _ in 0..60 { flow(Some(mid), Some((x as f32, y as f32)), 0.016); }
        let arc = Arc { mid, labels: &subs, hover: Some(2), t: 1.0, icons: &["", "", ""], marks: &[false; 3] };
        ring(&font, &labels, &["", "", "", "", "", "", "", "", ""], &[false; 9], 1.0, Some(2), Some(arc), None, &Center::Empty, 1, (127, 10, 253), 238).save_png("/tmp/preview_liquid.png").unwrap();
        ring(&font, &labels, &["", "", "", "", "", "", "", "", ""], &[false; 9], 1.0, Some(2), Some(Arc { mid, labels: &subs, hover: Some(2), t: 1.0, icons: &["", "", ""], marks: &[false; 3] }), None, &Center::Empty, 0, (127, 10, 253), 238).save_png("/tmp/preview_liquid_dark.png").unwrap();
        STYLE.store(0, std::sync::atomic::Ordering::Relaxed);
        flow(None, None, 1.0);
    }
}
