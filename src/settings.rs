//! Окно настроек: раскладка, отрисовка и щелчки. Сами значения читает и пишет win.rs
use crate::{draw::{colors, paint, text_at}, editor::rrect, items::t};
use ab_glyph::FontVec;
use tiny_skia::*;

pub const W: f32 = 500.0;
pub const H: f32 = 620.0;
pub const LANGS: [&str; 7] = ["Системный", "Русский", "English", "Español", "Deutsch", "Français", "Italiano"];

/// чем занята кнопка проверки обновлений
#[derive(Clone, Default, PartialEq)]
pub enum Button {
    #[default]
    Ready,
    /// идёт запрос; число - фаза крутящегося индикатора
    Busy(f32),
    /// пауза перед повторным нажатием, осталось секунд
    Wait(u64),
}

/// то, что окно показывает
#[derive(Clone, Default)]
pub struct Values {
    pub lang: usize, pub replace: bool, pub auto_update: bool, pub beta: bool,
    pub button: Button,
    /// кнопка сейчас нажата мышью
    pub pressed: bool,
    /// ответ проверки: что на сайте (версия, вид выпуска, коммит) и вывод
    pub found: String, pub verdict: String,
    /// надпись кнопки установки; пусто - кнопки нет
    pub install: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Close, Lang(usize), Replace, AutoUpdate, Beta, Check, Install }

type R = (f32, f32, f32, f32);
const CLOSE: R = (W - 48.0, 12.0, 32.0, 32.0);
const REPLACE: R = (16.0, 258.0, W - 32.0, 70.0);
const AUTO: R = (16.0, 370.0, W - 32.0, 40.0);
const BETA: R = (16.0, 412.0, W - 32.0, 62.0);
const CHECK: R = (24.0, 484.0, 220.0, 40.0);
const INSTALL: R = (254.0, 484.0, W - 278.0, 40.0);
fn lang(i: usize) -> R { (24.0 + (i % 3) as f32 * 152.0, 92.0 + (i / 3) as f32 * 44.0, 148.0, 38.0) }
fn inside(r: R, x: f32, y: f32) -> bool { x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3 }

/// во сколько раз увеличить окно: по масштабу Windows, а на большом экране без него - по высоте экрана
pub fn scale(dpi: i32, screen_height: i32) -> f32 { (dpi as f32 / 96.0).max(screen_height as f32 / 1080.0).clamp(1.0, 2.5) }

/// шапка, за которую окно перетаскивается (координаты без масштаба)
pub fn caption(x: f32, y: f32) -> bool { y < 54.0 && !inside(CLOSE, x, y) }

pub fn hit(x: f32, y: f32) -> Option<Act> {
    if let Some(i) = (0..LANGS.len()).find(|&i| inside(lang(i), x, y)) { return Some(Act::Lang(i)); }
    [(CLOSE, Act::Close), (REPLACE, Act::Replace), (AUTO, Act::AutoUpdate), (BETA, Act::Beta), (CHECK, Act::Check), (INSTALL, Act::Install)]
        .into_iter().find(|(r, _)| inside(*r, x, y)).map(|(_, a)| a)
}

/// рисунок окна; k - масштаб, все размеры ниже заданы для k = 1
pub fn render(font: &FontVec, v: &Values, palette: usize, accent: (u8, u8, u8), k: f32) -> Pixmap {
    let mut map = Pixmap::new((W * k).round() as u32, (H * k).round() as u32).expect("pixmap");
    let (base, ink) = colors(palette);
    let soft = |a: u8| [ink[0], ink[1], ink[2], a];
    let on_accent = if 299 * accent.0 as u32 + 587 * accent.1 as u32 + 114 * accent.2 as u32 > 140_000 { [24, 14, 4, 255] } else { [255, 255, 255, 255] };
    let fill = |map: &mut Pixmap, r: R, round: f32, p: Paint| if let Some(path) = rrect(r.0 * k, r.1 * k, r.2 * k, r.3 * k, round * k) { map.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None); };
    let write = |map: &mut Pixmap, s: &str, x: f32, y: f32, px: f32, color: [u8; 4], max: f32, center: bool| text_at(map, font, s, x * k, y * k, px * k, color, max * k, center);
    let stroke = |map: &mut Pixmap, path: Option<Path>, color: [u8; 4], width: f32| if let Some(path) = path { map.stroke_path(&path, &paint(color[0], color[1], color[2], color[3]), &Stroke { width: width * k, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None); };
    let line = |a: (f32, f32), b: (f32, f32)| { let mut p = PathBuilder::new(); p.move_to(a.0 * k, a.1 * k); p.line_to(b.0 * k, b.1 * k); p.finish() };
    // выключатель у правого края строки
    let switch = |map: &mut Pixmap, y: f32, on: bool| {
        let r = (W - 76.0, y - 12.0, 46.0, 24.0);
        fill(map, r, 12.0, if on { paint(accent.0, accent.1, accent.2, 255) } else { paint(ink[0], ink[1], ink[2], 50) });
        if let Some(knob) = PathBuilder::from_circle((if on { r.0 + 34.0 } else { r.0 + 12.0 }) * k, y * k, 9.0 * k) { map.fill_path(&knob, &paint(255, 255, 255, 255), FillRule::Winding, Transform::identity(), None); }
    };
    let button = |map: &mut Pixmap, r: R, label: &str, primary: bool, pressed: bool, enabled: bool| {
        // нажатая кнопка чуть меньше и темнее
        let r = if pressed { (r.0 + 2.0, r.1 + 1.0, r.2 - 4.0, r.3 - 2.0) } else { r };
        fill(map, r, 10.0, if primary { paint(accent.0, accent.1, accent.2, 255) } else { paint(ink[0], ink[1], ink[2], if pressed { 80 } else if enabled { 34 } else { 16 }) });
        write(map, label, r.0 + r.2 / 2.0, r.1 + r.3 / 2.0, 16.0, if primary { on_accent } else if enabled { ink } else { soft(120) }, r.2 - 16.0, true);
    };

    fill(&mut map, (0.0, 0.0, W, H), 14.0, paint(base.0, base.1, base.2, 252));
    stroke(&mut map, rrect(0.5, 0.5, W * k - 1.0, H * k - 1.0, 14.0 * k), soft(46), 1.2);
    write(&mut map, &t("Настройки"), 24.0, 29.0, 21.0, ink, 340.0, false);
    let c = CLOSE;
    stroke(&mut map, line((c.0 + 9.0, c.1 + 9.0), (c.0 + 23.0, c.1 + 23.0)), soft(190), 1.8);
    stroke(&mut map, line((c.0 + 23.0, c.1 + 9.0), (c.0 + 9.0, c.1 + 23.0)), soft(190), 1.8);

    let section = |map: &mut Pixmap, name: &str, y: f32| write(map, &t(name), 24.0, y, 14.0, soft(140), 320.0, false);
    section(&mut map, "Язык", 72.0);
    for (i, name) in LANGS.iter().enumerate() {
        let r = lang(i);
        let on = v.lang == i;
        fill(&mut map, r, 10.0, if on { paint(accent.0, accent.1, accent.2, 255) } else { paint(ink[0], ink[1], ink[2], 24) });
        write(&mut map, &t(name), r.0 + r.2 / 2.0, r.1 + r.3 / 2.0, 16.0, if on { on_accent } else { ink }, r.2 - 12.0, true);
    }
    section(&mut map, "Сохранение", 244.0);
    fill(&mut map, REPLACE, 12.0, paint(ink[0], ink[1], ink[2], 14));
    write(&mut map, &t("Заменять оригинал вместо копии"), 28.0, 281.0, 16.0, ink, W - 130.0, false);
    write(&mut map, &t("Прежний файл попадает в корзину"), 28.0, 307.0, 14.0, soft(140), W - 130.0, false);
    switch(&mut map, 281.0, v.replace);
    section(&mut map, "Обновления", 354.0);
    write(&mut map, &t("Проверять обновления автоматически"), 28.0, 390.0, 16.0, ink, W - 130.0, false);
    switch(&mut map, 390.0, v.auto_update);
    write(&mut map, &t("Участвовать в бета-версиях"), 28.0, 430.0, 16.0, ink, W - 130.0, false);
    write(&mut map, &t("Брать самый свежий выпуск, включая пре-релизы"), 28.0, 455.0, 14.0, soft(140), W - 130.0, false);
    switch(&mut map, 430.0, v.beta);

    match v.button {
        Button::Ready => button(&mut map, CHECK, &t("Проверить сейчас"), false, v.pressed, true),
        Button::Wait(s) => button(&mut map, CHECK, &format!("{} ({s})", t("Проверить сейчас")), false, false, false),
        Button::Busy(phase) => {
            button(&mut map, CHECK, "", false, false, false);
            write(&mut map, &t("Проверка…"), CHECK.0 + 48.0, CHECK.1 + CHECK.3 / 2.0, 16.0, ink, CHECK.2 - 56.0, false);
            // крутящаяся дуга
            let (cx, cy) = (CHECK.0 + 26.0, CHECK.1 + CHECK.3 / 2.0);
            let mut arc = PathBuilder::new();
            for i in 0..=20 {
                let a = phase + i as f32 * 0.22;
                let (x, y) = ((cx + 9.0 * a.cos()) * k, (cy + 9.0 * a.sin()) * k);
                if i == 0 { arc.move_to(x, y) } else { arc.line_to(x, y) }
            }
            stroke(&mut map, arc.finish(), [accent.0, accent.1, accent.2, 255], 2.4);
        }
    }
    if !v.install.is_empty() { button(&mut map, INSTALL, &v.install, true, false, true); }
    write(&mut map, &v.verdict, 24.0, 547.0, 16.0, ink, W - 48.0, false);
    write(&mut map, &v.found, 24.0, 571.0, 14.0, soft(160), W - 48.0, false);
    write(&mut map, &format!("{}: AltRing v{}", t("Установлено"), env!("CARGO_PKG_VERSION")), 24.0, H - 22.0, 13.0, soft(110), W - 48.0, false);
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_reach_every_row() {
        let mid = |r: R| hit(r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
        for i in 0..LANGS.len() { assert_eq!(mid(lang(i)), Some(Act::Lang(i))); }
        assert_eq!([CLOSE, REPLACE, AUTO, BETA, CHECK, INSTALL].map(mid), [Act::Close, Act::Replace, Act::AutoUpdate, Act::Beta, Act::Check, Act::Install].map(Some));
        assert!(caption(100.0, 20.0) && !caption(W - 30.0, 26.0) && hit(100.0, 20.0).is_none());
        assert_eq!((scale(96, 1080), scale(96, 768), scale(144, 1080), scale(96, 2160), scale(480, 4320)), (1.0, 1.0, 1.5, 2.0, 2.5));
    }

    #[test]
    fn preview_settings() {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        let v = Values { lang: 1, replace: true, auto_update: true, beta: true, button: Button::Busy(1.0), found: "v1.2.0 · пре-релиз · коммит a1b2c3d".into(), verdict: "Доступно обновление".into(), install: "Обновить".into(), ..Values::default() };
        render(&font, &v, 1, (127, 10, 253), 1.0).save_png("/tmp/preview_settings.png").unwrap();
    }
}
