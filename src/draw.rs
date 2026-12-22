use ab_glyph::{Font, FontVec, ScaleFont};
use tiny_skia::*;

/// шрифт программы: нужен и окнам, и пометкам, которые рисуются в файл
pub static FONT: std::sync::OnceLock<FontVec> = std::sync::OnceLock::new();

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

fn polar(deg: f32, r: f32) -> (f32, f32) { (C + r * deg.to_radians().cos(), C + r * deg.to_radians().sin()) }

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
    if let Some(c) = PathBuilder::from_circle(x, y, 9.0) {
        map.fill_path(&c, &paint(accent.0, accent.1, accent.2, 255), FillRule::Winding, Transform::identity(), None);
        map.stroke_path(&c, &paint(rim[0], rim[1], rim[2], 200), &Stroke { width: 1.5, ..Stroke::default() }, Transform::identity(), None);
    }
    let mut b = PathBuilder::new();
    b.move_to(x - 4.0, y); b.line_to(x - 1.0, y + 3.5); b.line_to(x + 4.5, y - 3.5);
    if let Some(p) = b.finish() { map.stroke_path(&p, &paint(255, 255, 255, 255), &Stroke { width: 2.0, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() }, Transform::identity(), None); }
}

pub struct Arc<'a> { pub mid: f32, pub labels: &'a [&'a str], pub hover: Option<usize>, pub t: f32, pub icons: &'a [&'a str], pub marks: &'a [bool] }

#[allow(clippy::too_many_arguments)]
/// body - непрозрачность подложки секторов (0..255)
pub fn ring(font: &FontVec, labels: &[&str], icons: &[&str], marks: &[bool], pop: f32, hover: Option<usize>, arc: Option<Arc>, fading: Option<Arc>, center: &Center, palette: usize, accent: (u8, u8, u8), body: u8) -> Pixmap {
    let mut map = Pixmap::new(SIZE, SIZE).expect("pixmap");
    let (base, ink) = colors(palette);
    // оникс должен быть заметно чернее остальных тем
    let body = if palette == 4 { body.saturating_add(60) } else { body };
    let step = 360.0 / labels.len().max(1) as f32;
    // мягкая тень под кольцом
    for i in 0..7 {
        if let Some(c) = PathBuilder::from_circle(C, C + 2.0, 156.0 + i as f32) { map.stroke_path(&c, &paint(0, 0, 0, 34 - i * 5), &Stroke { width: 1.5, ..Stroke::default() }, Transform::identity(), None); }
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
            if let Some(g) = LinearGradient::new(Point::from_xy(C, C - 160.0), Point::from_xy(C, C + 160.0),
                vec![GradientStop::new(0.0, Color::from_rgba8(255, 255, 255, if palette == 4 { 6 } else { 26 })), GradientStop::new(1.0, Color::from_rgba8(0, 0, 0, 38))], SpreadMode::Pad, Transform::identity()) {
                glow.shader = g;
                map.fill_path(&p, &glow, FillRule::Winding, Transform::identity(), None);
            }
            // у почти чёрных тем тонкая светлая кромка; она идёт по самому сектору и выдвигается вместе с ним
            if matches!(palette, 2 | 4) {
                map.stroke_path(&p, &paint(255, 255, 255, 60), &Stroke { width: 1.5, ..Stroke::default() }, Transform::identity(), None);
            }
        }
        let (x, y) = polar(mid, 111.0 + lift / 2.0);
        let color = if hot { [24, 14, 4, 255] } else { ink };
        crate::icons::draw(&mut map, icons.get(i).copied().unwrap_or(""), x, y - 10.0, 1.1, color);
        text(&mut map, font, label, x, y + 14.0, if labels.len() > 7 { 13.0 } else { 15.0 }, color, 84.0);
        if marks.get(i) == Some(&true) { check(&mut map, x + 34.0, y - 24.0, accent, ink); }
    }
    // зазоры одинаковой ширины между секторами
    let mut gap = paint(0, 0, 0, 255);
    gap.blend_mode = BlendMode::Clear;
    for i in 0..labels.len() {
        let deg = -90.0 + step * (i as f32 + 0.5);
        let mut b = PathBuilder::new();
        let (x, y) = polar(deg, 60.0); b.move_to(x, y);
        let (x, y) = polar(deg, 170.0); b.line_to(x, y);
        if let Some(p) = b.finish() { map.stroke_path(&p, &gap, &Stroke { width: 3.0, ..Stroke::default() }, Transform::identity(), None); }
    }
    // уходящие кружки рисуются под новыми: прежний сектор плавно втягивает их, пока новый выпускает свои
    for a in fading.iter().chain(arc.iter()) { bubbles(&mut map, font, a, base, ink, accent); }
    let disc = |map: &mut Pixmap, p: &Paint| if let Some(c) = PathBuilder::from_circle(C, C, 60.0) { map.fill_path(&c, p, FillRule::Winding, Transform::identity(), None) };
    let soft = |a: u8| [ink[0], ink[1], ink[2], a];
    match center {
        Center::Empty => {}
        Center::Cancel => {
            disc(&mut map, &paint(0, 0, 0, 110));
            let mut b = PathBuilder::new();
            b.move_to(C - 13.0, C - 13.0); b.line_to(C + 13.0, C + 13.0);
            b.move_to(C + 13.0, C - 13.0); b.line_to(C - 13.0, C + 13.0);
            if let Some(p) = b.finish() { map.stroke_path(&p, &paint(255, 255, 255, 70), &Stroke { width: 3.0, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None); }
        }
        Center::Brand(label) => {
            // подложка почти прозрачна: надпись не должна бросаться в глаза
            disc(&mut map, &paint(base.0, base.1, base.2, (body as u32 * 40 / 100) as u8));
            // курсор в центре закрыл бы надпись, поэтому она ниже
            text(&mut map, font, label, C, C + 30.0, 13.0, soft(100), 108.0);
        }
        Center::File { name, size } => {
            disc(&mut map, &paint(base.0, base.1, base.2, 238));
            text(&mut map, font, name, C, C - 11.0, 14.0, ink, 108.0);
            text(&mut map, font, &human(*size), C, C + 12.0, 13.0, soft(160), 108.0);
        }
        Center::Shrink { name, old, new, note } => {
            disc(&mut map, &paint(base.0, base.1, base.2, 238));
            text(&mut map, font, name, C, C - 38.0, 11.0, soft(150), 90.0);
            text(&mut map, font, &human(*old), C, C - 21.0, 13.0, [232, 84, 76, 190], 108.0);
            let (main, delta) = match new {
                Some(n) => (format!("≈ {}", human(*n)), format!("{:+.0}%", (*n as f64 / (*old).max(1) as f64 - 1.0) * 100.0)),
                None => ("…".into(), String::new()),
            };
            let green = if palette == 1 { [24, 132, 72, 255] } else { [86, 214, 130, 255] };
            text(&mut map, font, &main, C, C - 1.0, 19.0, green, 112.0);
            text(&mut map, font, &delta, C, C + 18.0, 11.0, soft(140), 100.0);
            text(&mut map, font, note, C, C + 35.0, 11.0, soft(190), 106.0);
        }
    }
    // почти невидимые пиксели: окно ловит курсор и в зазорах, и в пустом центре
    for (i, px) in map.pixels_mut().iter_mut().enumerate() {
        let (x, y) = ((i as u32 % SIZE) as f32 - C, (i as u32 / SIZE) as f32 - C);
        if px.alpha() == 0 && x.hypot(y) <= if arc.is_some() { 234.0 } else { 156.0 } { *px = PremultipliedColorU8::from_rgba(0, 0, 0, 1).expect("alpha"); }
    }
    map
}

/// кружки подменю: выезжают по очереди с лёгким перелётом (t растёт) и так же втягиваются обратно (t падает)
fn bubbles(map: &mut Pixmap, font: &FontVec, arc: &Arc, base: (u8, u8, u8), ink: [u8; 4], accent: (u8, u8, u8)) {
    let n = arc.labels.len();
    for (i, label) in arc.labels.iter().enumerate() {
        // кружки выезжают по очереди, с лёгким перелётом
        let t = (arc.t * 1.6 - i as f32 * 0.09).clamp(0.0, 1.0);
        if t == 0.0 { continue; }
        let back = 1.0 + 2.2 * (t - 1.0).powi(3) + 1.2 * (t - 1.0).powi(2);
        let (dx, dy) = crate::photo::bubble(arc.mid as f64, i, n, back as f64);
        let (x, y) = (C + dx as f32, C + dy as f32);
        let hot = arc.hover == Some(i);
        let fill = if hot { paint(accent.0, accent.1, accent.2, 255) } else { paint(base.0, base.1, base.2, 242) };
        // связь с основным кольцом
        let mut b = PathBuilder::new();
        let (sx, sy) = polar(arc.mid + (dy.atan2(dx).to_degrees() as f32 - arc.mid + 540.0).rem_euclid(360.0) * 0.5 - 90.0, 155.0);
        b.move_to(sx, sy); b.line_to(x, y);
        if let Some(p) = b.finish() { map.stroke_path(&p, &paint(accent.0, accent.1, accent.2, if hot { 255 } else { 130 }), &Stroke { width: if hot { 6.0 } else { 3.0 }, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None); }
        // кружок вырастает из точки, а не возникает сразу готовым (и так же исчезает при втягивании)
        let grow = (t / 0.2).min(1.0);
        if let Some(c) = PathBuilder::from_circle(x, y, 35.0 * t.max(0.3) * grow) { map.fill_path(&c, &fill, FillRule::Winding, Transform::identity(), None); }
        // значок и подпись проявляются плавно, а не включаются разом
        let shown = ((t - 0.45) / 0.3).clamp(0.0, 1.0);
        if shown > 0.0 {
            let mut color = if hot { [24, 14, 4, 255] } else { ink };
            color[3] = (color[3] as f32 * shown) as u8;
            crate::icons::draw(map, arc.icons.get(i).copied().unwrap_or(""), x, y - 7.0, 0.85, color);
            text(map, font, label, x, y + 13.0, 12.0, color, 66.0);
            if arc.marks.get(i) == Some(&true) { check(map, x + 26.0, y - 26.0, accent, ink); }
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

    /// кольцо для фото целиком: девять секторов, открыта «Рамка»
    #[test]
    fn preview_photo_ring() {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        let items = crate::items::ring(0, &[], "png", false, 1);
        let key = |i: &crate::items::Item| if i.act.is_empty() { i.sub.first().map_or("", |s| s.act) } else { i.act };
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
        let mut sheet = Pixmap::new(SIZE * 3, SIZE).unwrap();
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
        let mut sheet = Pixmap::new(SIZE * 3, SIZE).unwrap();
        let mut bg = Pixmap::new(SIZE * 3, SIZE).unwrap();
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
}
