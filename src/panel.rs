//! Окна модулей: список модулей и окно с элементами кнопки модуля. Раскладка общая для рисунка и щелчков
use crate::{draw::{colors, paint, text_at}, editor::rrect, items::t, modules::{Control, Module}};
use ab_glyph::FontVec;
use tiny_skia::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tag { None, Close, Toggle(usize), Delete(usize), Info(usize), AddFile, AddLink, Template, Control(usize), Apply, Graph, Play, Seek }

#[derive(Clone, Debug)]
pub enum Kind {
    Text { small: bool }, Switch(bool), Button { primary: bool }, Slider(f32, String), Band(f32, String),
    Close, Trash,
    /// имя модуля и версия справа от него
    Name(String),
    /// точки графика: номер элемента окна, частота, усиление, предел; спектр - уровни 0..1 слева направо
    Graph { nodes: Vec<(usize, f32, f32, f32)>, spectrum: Vec<f32>, active: Option<usize> },
    /// прослушивание: играет ли, доля пройденного, время
    Play(bool), Seek(f32, String),
}

#[derive(Clone, Debug)]
pub struct Elem { pub r: (f32, f32, f32, f32), pub title: String, pub kind: Kind, pub tag: Tag }

pub struct Layout { pub w: f32, pub h: f32, pub title: String, pub elems: Vec<Elem> }

const W: f32 = 500.0;
fn elem(x: f32, y: f32, w: f32, h: f32, title: impl Into<String>, kind: Kind, tag: Tag) -> Elem { Elem { r: (x, y, w, h), title: title.into(), kind, tag } }
fn close(w: f32) -> Elem { elem(w - 48.0, 12.0, 32.0, 32.0, "", Kind::Close, Tag::Close) }

/// перенос по словам: ширина в знаках
fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in s.split_whitespace() {
        let last = lines.last_mut().expect("есть строка");
        if !last.is_empty() && last.chars().count() + word.chars().count() >= width { lines.push(word.into()); }
        else { if !last.is_empty() { last.push(' '); } last.push_str(word); }
    }
    lines
}
fn label(y: f32, w: f32, s: impl Into<String>, small: bool) -> Elem { elem(24.0, y, w - 48.0, 22.0, s, Kind::Text { small }, Tag::None) }

/// open - модуль, у которого раскрыто описание
pub fn manager(modules: &[Module], open: Option<usize>) -> Layout {
    let mut e = vec![close(W)];
    let mut y = 62.0;
    if modules.is_empty() { e.push(label(y, W, t("Модулей пока нет"), true)); y += 36.0; }
    for (i, m) in modules.iter().enumerate().take(8) {
        e.push(elem(24.0, y, 330.0, 24.0, m.name.clone(), Kind::Name(m.version.clone()), Tag::Info(i)));
        let about = if m.error.is_empty() { format!("{} · {}: {}", m.author, t("доступ"), if m.needs.is_empty() { "—" } else { &m.needs }) } else { m.error.clone() };
        e.push(elem(24.0, y + 24.0, 330.0, 20.0, about, Kind::Text { small: true }, Tag::Info(i)));
        e.push(elem(W - 130.0, y + 6.0, 62.0, 34.0, "", Kind::Switch(m.on), Tag::Toggle(i)));
        e.push(elem(W - 62.0, y + 6.0, 38.0, 34.0, "", Kind::Trash, Tag::Delete(i)));
        y += 52.0;
        if open == Some(i) {
            let text = if m.description.is_empty() { t("Описания нет").to_string() } else { m.description.clone() };
            for line in wrap(&text, 56) { e.push(label(y, W, line, true)); y += 20.0; }
        }
        y += 6.0;
    }
    y += 8.0;
    for (i, (name, tag)) in [("Из файла", Tag::AddFile), ("По ссылке", Tag::AddLink), ("Шаблон", Tag::Template)].into_iter().enumerate() {
        e.push(elem(24.0 + i as f32 * 152.0, y, 148.0, 40.0, t(name), Kind::Button { primary: i == 0 }, tag));
    }
    e.push(label(y + 50.0, W, t("Ссылка берётся из буфера обмена"), true));
    Layout { w: W, h: y + 90.0, title: t("Модули").into(), elems: e }
}

fn shown(v: f32) -> String { if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") } }

/// окно кнопки модуля: соседние band встают в один ряд
pub fn form(title: &str, controls: &[Control], values: &[f32], preview: Option<&Preview>) -> Layout {
    let graph: Vec<(usize, f32, f32, f32)> = controls.iter().zip(values).enumerate().filter(|(_, (c, _))| c.kind == "band" && c.hz > 0.0)
        .map(|(i, (c, &v))| (i, c.hz, v, c.max.abs().max(c.min.abs()))).collect();
    let bands = controls.iter().filter(|c| c.kind == "band" && c.hz <= 0.0).count();
    let w = if graph.is_empty() { (bands as f32 * 46.0 + 48.0).max(W) } else { 680.0 };
    let mut e = vec![close(w)];
    let (mut y, mut column) = (64.0, 0usize);
    if !graph.is_empty() {
        let kind = Kind::Graph { nodes: graph, spectrum: preview.map_or(Vec::new(), |p| p.spectrum.clone()), active: preview.and_then(|p| p.active) };
        e.push(elem(24.0, y, w - 48.0, 260.0, "", kind, Tag::Graph));
        y += 272.0;
    }
    if let Some(p) = preview {
        e.push(elem(24.0, y, 44.0, 36.0, "", Kind::Play(p.playing), Tag::Play));
        e.push(elem(80.0, y, w - 104.0, 36.0, "", Kind::Seek(p.ratio, p.time.clone()), Tag::Seek));
        y += 48.0;
    }
    let step = (w - 48.0) / bands.max(1) as f32;
    for (i, (c, &v)) in controls.iter().zip(values).enumerate() {
        let ratio = (v - c.min) / (c.max - c.min).max(f32::EPSILON);
        if c.kind == "band" && c.hz > 0.0 { continue; }
        if c.kind == "band" {
            e.push(elem(24.0 + column as f32 * step, y, step, 210.0, c.title.clone(), Kind::Band(ratio, shown(v)), Tag::Control(i)));
            column += 1;
            if controls.get(i + 1).is_none_or(|n| n.kind != "band") { y += 222.0; column = 0; }
            continue;
        }
        match c.kind.as_str() {
            "toggle" => e.push(elem(24.0, y, w - 48.0, 34.0, c.title.clone(), Kind::Switch(v > 0.5), Tag::Control(i))),
            "choice" => {
                let name = c.options.get(v as usize - 1).cloned().unwrap_or_default();
                e.push(elem(24.0, y, w - 48.0, 34.0, format!("{}: {name}", c.title), Kind::Button { primary: false }, Tag::Control(i)));
            }
            _ => e.push(elem(24.0, y, w - 48.0, 48.0, c.title.clone(), Kind::Slider(ratio, shown(v)), Tag::Control(i))),
        }
        y += if c.kind == "slider" { 58.0 } else { 44.0 };
    }
    e.push(elem(w - 204.0, y + 6.0, 180.0, 40.0, t("Применить"), Kind::Button { primary: true }, Tag::Apply));
    Layout { w, h: y + 66.0, title: title.into(), elems: e }
}

/// то, что окно знает о прослушивании
#[derive(Clone, Default)]
pub struct Preview { pub playing: bool, pub ratio: f32, pub time: String, pub spectrum: Vec<f32>, pub active: Option<usize> }

const LOW: f32 = 30.0;
const HIGH: f32 = 20000.0;
/// частота по доле ширины графика (шкала логарифмическая)
pub fn hz_at(x: f32) -> f32 { LOW * (HIGH / LOW).powf(x.clamp(0.0, 1.0)) }
fn x_of(hz: f32) -> f32 { (hz / LOW).ln() / (HIGH / LOW).ln() }

/// усиление всех полос на частоте hz, дБ (те же колокола шириной в октаву, что у фильтра equalizer)
pub fn response(nodes: &[(usize, f32, f32, f32)], hz: f32) -> f32 {
    const RATE: f32 = 48000.0;
    let w = std::f32::consts::TAU * hz / RATE;
    nodes.iter().filter(|n| n.2 != 0.0).map(|&(_, f0, gain, _)| {
        let a = 10f32.powf(gain / 40.0);
        let w0 = std::f32::consts::TAU * f0 / RATE;
        let alpha = w0.sin() * (std::f32::consts::LN_2 / 2.0 * w0 / w0.sin()).sinh();
        let power = |top: f32| {
            let (b0, b1, b2) = (1.0 + alpha * top, -2.0 * w0.cos(), 1.0 - alpha * top);
            let re = b0 + b1 * w.cos() + b2 * (2.0 * w).cos();
            let im = b1 * w.sin() + b2 * (2.0 * w).sin();
            re * re + im * im
        };
        10.0 * (power(a) / power(1.0 / a)).log10()
    }).sum()
}

/// уровни 0..1 по частотам от низких к высоким для куска звука (алгоритм Гёрцеля с окном Ханна)
pub fn spectrum(samples: &[i16], rate: u32) -> Vec<f32> {
    let n = samples.len();
    if n < 256 { return Vec::new(); }
    let window: Vec<f32> = samples.iter().enumerate().map(|(i, &s)| s as f32 / 32768.0 * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos())).collect();
    (0..72).map(|k| {
        let c = 2.0 * (std::f32::consts::TAU * hz_at(k as f32 / 71.0).min(rate as f32 * 0.45) / rate as f32).cos();
        let (mut a, mut b) = (0.0f32, 0.0f32);
        for &s in &window { (a, b) = (s + c * a - b, a); }
        let level = (a * a + b * b - c * a * b).max(0.0).sqrt() / n as f32 * 4.0;
        ((20.0 * level.max(1e-6).log10() + 70.0) / 65.0).clamp(0.0, 1.0)
    }).collect()
}

/// точка графика, которую берёт мышь: ближайшая по горизонтали
pub fn nearest(e: &Elem, x: f32) -> Option<usize> {
    let Kind::Graph { nodes, .. } = &e.kind else { return None };
    let at = |n: &(usize, f32, f32, f32)| (e.r.0 + x_of(n.1) * e.r.2 - x).abs();
    nodes.iter().min_by(|a, b| at(a).total_cmp(&at(b))).map(|n| n.0)
}

/// что под курсором (координаты без масштаба)
pub fn hit(l: &Layout, x: f32, y: f32) -> Option<&Elem> {
    l.elems.iter().find(|e| e.tag != Tag::None && x >= e.r.0 && x <= e.r.0 + e.r.2 && y >= e.r.1 && y <= e.r.1 + e.r.3)
}

/// новое значение ползунка по положению мыши; шаг 1 на широком диапазоне и 0.5 на узком
pub fn drag(e: &Elem, c: &Control, x: f32, y: f32) -> f32 {
    let ratio = match e.kind {
        Kind::Graph { .. } => 1.0 - (y - e.r.1 - 14.0) / (e.r.3 - 40.0),
        Kind::Band(..) => 1.0 - (y - e.r.1 - 26.0) / (e.r.3 - 52.0),
        _ => (x - e.r.0 - 8.0) / (e.r.2 - 16.0),
    };
    let v = c.min + ratio.clamp(0.0, 1.0) * (c.max - c.min);
    let step = if c.max - c.min > 40.0 { 1.0 } else { 0.5 };
    (v / step).round() * step
}

pub fn render(font: &FontVec, l: &Layout, palette: usize, accent: (u8, u8, u8), k: f32) -> Pixmap {
    let mut map = Pixmap::new((l.w * k).round() as u32, (l.h * k).round() as u32).expect("pixmap");
    let (base, ink) = colors(palette);
    let soft = |a: u8| [ink[0], ink[1], ink[2], a];
    let on_accent = if 299 * accent.0 as u32 + 587 * accent.1 as u32 + 114 * accent.2 as u32 > 140_000 { [24, 14, 4, 255] } else { [255, 255, 255, 255] };
    let fill = |map: &mut Pixmap, r: (f32, f32, f32, f32), round: f32, c: [u8; 4]| if let Some(p) = rrect(r.0 * k, r.1 * k, r.2 * k, r.3 * k, round * k) { map.fill_path(&p, &paint(c[0], c[1], c[2], c[3]), FillRule::Winding, Transform::identity(), None); };
    let write = |map: &mut Pixmap, s: &str, x: f32, y: f32, px: f32, c: [u8; 4], max: f32, center: bool| text_at(map, font, s, x * k, y * k, px * k, c, max * k, center);
    let acc = [accent.0, accent.1, accent.2, 255];
    fill(&mut map, (0.0, 0.0, l.w, l.h), 14.0, [base.0, base.1, base.2, 252]);
    write(&mut map, &l.title, 24.0, 29.0, 21.0, ink, l.w - 90.0, false);
    for e in &l.elems {
        let (x, y, w, h) = e.r;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let line = |map: &mut Pixmap, pts: &[(f32, f32)], c: [u8; 4], width: f32| {
            let mut b = PathBuilder::new();
            for (i, &(x, y)) in pts.iter().enumerate() { if i == 0 { b.move_to(x * k, y * k) } else { b.line_to(x * k, y * k) } }
            if let Some(p) = b.finish() { map.stroke_path(&p, &paint(c[0], c[1], c[2], c[3]), &Stroke { width: width * k, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() }, Transform::identity(), None); }
        };
        match &e.kind {
            Kind::Close => {
                fill(&mut map, e.r, 10.0, soft(34));
                line(&mut map, &[(cx - 6.0, cy - 6.0), (cx + 6.0, cy + 6.0)], ink, 1.8);
                line(&mut map, &[(cx + 6.0, cy - 6.0), (cx - 6.0, cy + 6.0)], ink, 1.8);
            }
            Kind::Trash => {
                let red = [232, 84, 92, 255];
                fill(&mut map, e.r, 10.0, [232, 84, 92, 46]);
                line(&mut map, &[(cx - 8.0, cy - 5.0), (cx + 8.0, cy - 5.0)], red, 1.8);
                line(&mut map, &[(cx - 3.0, cy - 8.0), (cx + 3.0, cy - 8.0)], red, 1.8);
                line(&mut map, &[(cx - 6.0, cy - 5.0), (cx - 5.0, cy + 8.0), (cx + 5.0, cy + 8.0), (cx + 6.0, cy - 5.0)], red, 1.8);
                for dx in [-2.0, 2.0] { line(&mut map, &[(cx + dx, cy - 1.0), (cx + dx, cy + 4.0)], red, 1.4); }
            }
            Kind::Name(version) => {
                let f = ab_glyph::Font::as_scaled(font, 16.0);
                let wide: f32 = e.title.chars().map(|c| { use ab_glyph::ScaleFont; f.h_advance(f.glyph_id(c)) }).sum();
                write(&mut map, &e.title, x, cy, 16.0, ink, w - 60.0, false);
                write(&mut map, version, x + wide.min(w - 60.0) + 10.0, cy + 1.0, 13.0, soft(130), 50.0, false);
            }
            Kind::Play(on) => {
                fill(&mut map, e.r, 10.0, if *on { acc } else { soft(34) });
                let c = if *on { on_accent } else { ink };
                if *on { for dx in [-4.0, 4.0] { line(&mut map, &[(cx + dx, cy - 7.0), (cx + dx, cy + 7.0)], c, 3.0); } }
                else { line(&mut map, &[(cx - 4.0, cy - 8.0), (cx + 7.0, cy), (cx - 4.0, cy + 8.0), (cx - 4.0, cy - 8.0)], c, 2.4); }
            }
            Kind::Seek(ratio, time) => {
                let track = w - 72.0;
                fill(&mut map, (x, cy - 3.0, track, 6.0), 3.0, soft(34));
                fill(&mut map, (x, cy - 3.0, (track * ratio).max(6.0), 6.0), 3.0, acc);
                write(&mut map, time, x + w - 30.0, cy, 14.0, soft(170), 64.0, true);
            }
            Kind::Graph { nodes, spectrum, active } => {
                // тёмное поле при любой теме: так читаются спектр и кривая
                fill(&mut map, e.r, 12.0, [18, 22, 30, 255]);
                let range = nodes.iter().map(|n| n.3).fold(1.0, f32::max);
                let (top, len) = (y + 14.0, h - 40.0);
                let level = |db: f32| top + len * (0.5 - (db / range).clamp(-1.0, 1.0) / 2.0);
                for (hz, name) in [(100.0, "100"), (1000.0, "1к"), (10000.0, "10к")] {
                    let gx = x + x_of(hz) * w;
                    line(&mut map, &[(gx, top), (gx, top + len)], [255, 255, 255, 22], 1.0);
                    write(&mut map, name, gx, y + h - 12.0, 12.0, [255, 255, 255, 110], 40.0, true);
                }
                for db in [range / 2.0, 0.0, -range / 2.0] { line(&mut map, &[(x + 6.0, level(db)), (x + w - 6.0, level(db))], [255, 255, 255, if db == 0.0 { 50 } else { 20 }], 1.0); }
                // спектр: цвет переходит от фиолетового на низах к бирюзовому на верхах; кривая уже учтена
                let bar = w / spectrum.len().max(1) as f32;
                for (i, &s) in spectrum.iter().enumerate() {
                    let f = i as f32 / spectrum.len().max(2).saturating_sub(1) as f32;
                    let height = ((s + response(nodes, hz_at(f)) / 65.0).clamp(0.0, 1.0) * len).max(0.0);
                    if height < 1.0 || s <= 0.0 { continue; }
                    let mix = |a: f32, b: f32| (a + (b - a) * f) as u8;
                    fill(&mut map, (x + i as f32 * bar + 1.0, top + len - height, (bar - 2.0).max(1.0), height), 1.5, [mix(170.0, 40.0), mix(70.0, 220.0), mix(255.0, 200.0), 130]);
                }
                let curve: Vec<(f32, f32)> = (0..=160).map(|i| { let f = i as f32 / 160.0; (x + f * w, level(response(nodes, hz_at(f)))) }).collect();
                line(&mut map, &curve, [255, 255, 255, 40], 7.0);
                line(&mut map, &curve, [255, 255, 255, 235], 2.0);
                for (n, &(i, hz, gain, _)) in nodes.iter().enumerate() {
                    let (nx, ny) = (x + x_of(hz) * w, level(gain));
                    let hue = n as f32 / nodes.len().max(2).saturating_sub(1) as f32;
                    let mix = |a: f32, b: f32| (a + (b - a) * hue) as u8;
                    let color = [mix(255.0, 70.0), mix(110.0, 200.0), mix(150.0, 255.0), 255];
                    let size = if *active == Some(i) { 11.0 } else { 8.0 };
                    fill(&mut map, (nx - size, ny - size, size * 2.0, size * 2.0), size, color);
                    fill(&mut map, (nx - size + 3.0, ny - size + 3.0, size * 2.0 - 6.0, size * 2.0 - 6.0), size - 3.0, [18, 22, 30, 255]);
                    if *active == Some(i) { write(&mut map, &format!("{hz:.0} Гц  {gain:+.1} дБ"), x + w - 80.0, y + 18.0, 13.0, [255, 255, 255, 220], 150.0, true); }
                }
            }
            Kind::Text { small } => write(&mut map, &e.title, x, cy, if *small { 14.0 } else { 16.0 }, if *small { soft(150) } else { ink }, w, false),
            Kind::Button { primary } => {
                fill(&mut map, e.r, 10.0, if *primary { acc } else { soft(34) });
                write(&mut map, &e.title, cx, cy, 16.0, if *primary { on_accent } else { ink }, w - 10.0, true);
            }
            Kind::Switch(on) => {
                write(&mut map, &e.title, x, cy, 16.0, ink, w - 60.0, false);
                fill(&mut map, (x + w - 46.0, cy - 12.0, 46.0, 24.0), 12.0, if *on { acc } else { soft(50) });
                fill(&mut map, (x + w - if *on { 22.0 } else { 43.0 }, cy - 9.0, 18.0, 18.0), 9.0, [255, 255, 255, 255]);
            }
            Kind::Slider(ratio, value) => {
                write(&mut map, &e.title, x, y + 10.0, 16.0, ink, w - 80.0, false);
                write(&mut map, value, x + w - 20.0, y + 10.0, 14.0, soft(170), 60.0, true);
                fill(&mut map, (x, y + 32.0, w, 6.0), 3.0, soft(34));
                fill(&mut map, (x, y + 32.0, (w * ratio).max(6.0), 6.0), 3.0, acc);
                fill(&mut map, (x + (w - 16.0) * ratio, y + 27.0, 16.0, 16.0), 8.0, acc);
            }
            Kind::Band(ratio, value) => {
                let (top, len) = (y + 26.0, h - 52.0);
                write(&mut map, value, cx, y + 10.0, 13.0, soft(170), w, true);
                fill(&mut map, (cx - 3.0, top, 6.0, len), 3.0, soft(34));
                let knob = top + len * (1.0 - ratio);
                fill(&mut map, (cx - 3.0, knob.min(top + len / 2.0), 6.0, (knob - top - len / 2.0).abs()), 1.0, acc);
                fill(&mut map, (cx - 10.0, knob - 6.0, 20.0, 12.0), 6.0, acc);
                write(&mut map, &e.title, cx, y + h - 10.0, 13.0, soft(170), w, true);
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_drags_nodes_and_curve_matches_filter() {
        let m = crate::modules::parse(std::path::Path::new("equalizer.lua"), include_str!("../examples/modules/equalizer.lua"));
        let c = &m.buttons[0].window;
        let gains = [5.0, 7.0, 3.0, -2.0, -6.0, -1.0, 4.0, 6.0, 2.0, 0.0, 1.0];
        let tone: Vec<i16> = (0..2048).map(|i| ((i as f32 * 0.14).sin() * 9000.0 + (i as f32 * 0.9).sin() * 4000.0 + ((i * 7919 % 4001) as f32 - 2000.0)) as i16).collect();
        let preview = Preview { playing: true, ratio: 0.4, time: "1:12".into(), spectrum: spectrum(&tone, 44100), active: Some(4) };
        let l = form(&m.buttons[0].title, c, &gains, Some(&preview));
        let g = l.elems.iter().find(|e| e.tag == Tag::Graph).unwrap();
        assert_eq!(nearest(g, g.r.0), Some(0));
        assert_eq!(nearest(g, g.r.0 + g.r.2), Some(9));
        assert_eq!((drag(g, &c[0], 0.0, g.r.1), drag(g, &c[0], 0.0, g.r.1 + g.r.3)), (12.0, -12.0));
        assert!((response(&[(0, 1000.0, 6.0, 12.0)], 1000.0) - 6.0).abs() < 0.1 && response(&[(0, 1000.0, 6.0, 12.0)], 60.0).abs() < 0.3);
        let peak = spectrum(&tone, 44100);
        assert!(peak.len() == 72 && peak.iter().any(|&v| v > 0.6));
        assert!(l.elems.iter().all(|e| e.r.0 >= 0.0 && e.r.0 + e.r.2 <= l.w && e.r.1 + e.r.3 <= l.h));
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        render(&font, &l, 0, (127, 10, 253), 1.0).save_png("/tmp/eq.png").unwrap();
        render(&font, &manager(std::slice::from_ref(&m), Some(0)), 0, (127, 10, 253), 1.0).save_png("/tmp/mods.png").unwrap();
    }
}
