//! мини-редактор: обрезка по времени (видео, аудио) и кадрирование рамкой (фото, видео)
use crate::{draw::{colors, paint, text, text_at}, items::t};
use ab_glyph::FontVec;
use std::{path::PathBuf, process::Child, time::Instant};
use tiny_skia::*;

pub const W: f32 = 760.0;
const MIN: f64 = 0.1;
/// 0 - свободно, дальше соотношения сторон
const RATIOS: [(&str, f32); 5] = [("Свободно", 0.0), ("1:1", 1.0), ("16:9", 16.0 / 9.0), ("9:16", 9.0 / 16.0), ("4:3", 4.0 / 3.0)];
const TOOLS: [&str; 4] = ["Перо", "Стрелка", "Рамка", "Маркер"];
pub const MARK_COLORS: [[u8; 3]; 6] = [[235, 72, 72], [250, 204, 40], [255, 255, 255], [60, 140, 245], [48, 190, 120], [20, 20, 20]];
const TRACK: (f32, f32) = (40.0, 680.0);

type R = (f32, f32, f32, f32);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode { Trim, Crop, Volume, Mark, Play, Sign }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd { Close, Save, Play }

/// пометка: инструмент (0 перо, 1 стрелка, 2 рамка, 3 маркер, 4 тонкое перо подписи), цвет, точки в долях кадра, страница PDF
#[derive(Clone, Debug)]
pub struct Mark { pub tool: u8, pub color: [u8; 3], pub pts: Vec<(f32, f32)>, pub page: u16 }

#[derive(Clone, Copy, Debug)]
pub enum Drag { None, Start, End, Scrub, Corner(f32, f32), Shift(f32, f32, [f32; 4]), Vol, Draw }

/// снимок правок для отмены и возврата
#[derive(Clone)]
pub struct Snap { start: f64, end: f64, crop: [f32; 4], ratio: usize, db: f32, marks: Vec<Mark> }

pub struct Ed {
    pub id: u32, pub file: PathBuf, pub mode: Mode, pub audio: bool,
    pub dur: f64, pub start: f64, pub end: f64,
    /// текущий момент: показан в просмотре, рисуется белой линией
    pub pos: f64,
    pub thumbs: Vec<Option<Pixmap>>, pub peaks: Vec<f32>, pub frame: Option<Pixmap>,
    /// рамка кадра: x, y, w, h в долях
    pub crop: [f32; 4], pub ratio: usize,
    pub db: f32,
    pub marks: Vec<Mark>, pub cur: Option<Mark>, pub tool: usize, pub color: usize,
    /// подпись PDF: текущая страница, всего страниц, страница, которую нужно подгрузить
    pub page: usize, pub pages: usize, pub reload: Option<usize>, pub tall: f32,
    pub note: String, pub drag: Drag, pub sel: u8,
    /// воспроизведение: звук идёт отдельным процессом без окна, кадры приходят из потока
    pub playing: bool, pub gen: u32, pub audio_child: Option<Child>, pub clock: Option<(Instant, f64)>,
    /// пользователь тронул шкалу: воспроизведение нужно остановить
    pub stop_req: bool,
    /// после перемотки при воспроизведении оно продолжается с нового места
    pub resume: bool,
    /// громкость изменилась во время воспроизведения: звук перезапускается с текущего места
    pub restart_audio: bool, pub audio_at: Option<Instant>, pub play_end: f64,
    pub video: bool, pub hist: Vec<Snap>, pub undone: Vec<Snap>, pub peaks_abs: Vec<f32>,
    /// запрошенный кадр и признак того, что поток уже занят
    pub want: Option<f64>, pub busy: bool,
}

pub fn clock(s: f64) -> String {
    let tenths = (s.max(0.0) * 10.0).round() as u64;
    let (d, sec) = (tenths % 10, tenths / 10);
    let (h, m, ss) = (sec / 3600, sec / 60 % 60, sec % 60);
    if h > 0 { format!("{h}:{m:02}:{ss:02}.{d}") } else { format!("{m}:{ss:02}.{d}") }
}

/// рамка по углу: anchor - противоположный угол (доли), mouse - мышь (доли); ratio - ширина/высота в пикселях
pub fn resize(anchor: (f32, f32), mouse: (f32, f32), ratio: Option<f32>, aspect: f32) -> [f32; 4] {
    let (ax, ay) = anchor;
    let (mx, my) = (mouse.0.clamp(0.0, 1.0), mouse.1.clamp(0.0, 1.0));
    let (sx, sy) = (if mx >= ax { 1.0 } else { -1.0 }, if my >= ay { 1.0 } else { -1.0 });
    let (mut w, mut h) = ((mx - ax).abs().max(0.02), (my - ay).abs().max(0.02));
    if let Some(r) = ratio {
        if w * aspect / h > r { w = h * r / aspect } else { h = w * aspect / r }
        let (max_w, max_h) = (if sx > 0.0 { 1.0 - ax } else { ax }, if sy > 0.0 { 1.0 - ay } else { ay });
        if w > max_w { w = max_w; h = w * aspect / r; }
        if h > max_h { h = max_h; w = h * r / aspect; }
    }
    [(ax + sx * w).min(ax), (ay + sy * h).min(ay), w, h]
}

fn inside(r: R, x: f32, y: f32) -> bool { x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3 }

impl Ed {
    pub fn new(id: u32, file: PathBuf, mode: Mode, kind: usize) -> Ed {
        Ed { id, file, mode, audio: kind == 2, dur: 0.0, start: 0.0, end: 0.0, pos: 0.0, thumbs: Vec::new(), peaks: Vec::new(), frame: None,
            crop: [0.0, 0.0, 1.0, 1.0], ratio: 0, db: 0.0, marks: Vec::new(), cur: None, tool: if mode == Mode::Sign { 4 } else { 0 }, color: if mode == Mode::Sign { 3 } else { 0 }, page: 0, pages: 1, reload: None, tall: 780.0,
            note: String::new(), drag: Drag::None, sel: 0, playing: false, gen: 0, audio_child: None, clock: None, stop_req: false, resume: false, restart_audio: false, audio_at: None, play_end: 0.0,
            video: kind == 1, hist: Vec::new(), undone: Vec::new(), peaks_abs: Vec::new(), want: None, busy: false }
    }

    pub fn height(&self) -> f32 {
        match (self.mode, self.audio) {
            (Mode::Crop, _) => if self.video { 548.0 } else { 500.0 },
            (Mode::Mark, _) => 548.0,
            (Mode::Sign, _) => self.tall,
            (Mode::Volume, _) => 320.0,
            (_, true) => 292.0,
            _ => 490.0,
        }
    }
    fn btn_y(&self) -> f32 { self.height() - 56.0 }
    fn preview(&self) -> R {
        let h = self.height();
        (20.0, 52.0, W - 40.0, match self.mode { Mode::Crop => if self.video { h - 168.0 } else { h - 160.0 }, Mode::Mark | Mode::Sign => h - 172.0, _ => 270.0 })
    }
    fn strip(&self) -> R { if self.audio { (20.0, 60.0, W - 40.0, 140.0) } else { (20.0, 338.0, W - 40.0, 64.0) } }
    /// дорожка времени: у «Кадра» это тонкая полоса под просмотром
    fn track(&self) -> R { if self.mode == Mode::Crop { (92.0, self.btn_y() - 50.0, W - 112.0, 34.0) } else { self.strip() } }
    fn close(&self) -> R { (W - 44.0, 8.0, 28.0, 28.0) }
    fn undo_btn(&self) -> R { (W - 124.0, 8.0, 28.0, 28.0) }
    fn redo_btn(&self) -> R { (W - 84.0, 8.0, 28.0, 28.0) }
    fn save(&self) -> R { (W - 170.0, self.btn_y(), 150.0, 36.0) }
    fn cancel(&self) -> R { (W - 300.0, self.btn_y(), 110.0, 36.0) }
    fn play_btn(&self) -> R { if self.mode == Mode::Crop { (20.0, self.btn_y() - 50.0, 56.0, 34.0) } else { (20.0, self.btn_y(), 56.0, 36.0) } }
    fn chip(&self, i: usize) -> R { (20.0 + i as f32 * 84.0, if matches!(self.mode, Mode::Mark | Mode::Sign) { self.btn_y() - 50.0 } else { self.btn_y() }, 78.0, 36.0) }
    /// подпись PDF: «‹», «›», затем выбор пера: 0 и 1 листание, 2 свободное рисование, 3 прямая линия
    fn sign_chip(&self, i: usize) -> R {
        let y = self.btn_y() - 50.0;
        match i { 0 => (20.0, y, 40.0, 36.0), 1 => (66.0, y, 40.0, 36.0), 2 => (196.0, y, 86.0, 36.0), _ => (286.0, y, 86.0, 36.0) }
    }
    fn dot(&self, i: usize) -> (f32, f32) { (390.0 + i as f32 * 36.0, self.btn_y() - 32.0) }
    fn slider(&self) -> R { (TRACK.0 - 14.0, 96.0, TRACK.1 + 28.0, 50.0) }

    fn snap(&self) -> Snap { Snap { start: self.start, end: self.end, crop: self.crop, ratio: self.ratio, db: self.db, marks: self.marks.clone() } }
    fn push_hist(&mut self) {
        self.hist.push(self.snap());
        if self.hist.len() > 200 { self.hist.remove(0); }
        self.undone.clear();
    }
    fn restore(&mut self, s: Snap) {
        (self.start, self.end, self.crop, self.ratio, self.db, self.marks) = (s.start, s.end, s.crop, s.ratio, s.db, s.marks);
        self.cur = None;
        if self.dur > 0.0 && !self.playing { self.pos = self.pos.clamp(self.start, self.end); self.want = Some(self.pos); }
    }
    pub fn undo(&mut self) { if let Some(prev) = self.hist.pop() { self.undone.push(self.snap()); self.restore(prev); } }
    pub fn redo(&mut self) { if let Some(next) = self.undone.pop() { self.hist.push(self.snap()); self.restore(next); } }

    pub fn can_save(&self) -> bool {
        match self.mode {
            Mode::Trim => self.dur > 0.0 && self.end - self.start >= MIN,
            Mode::Crop => self.frame.is_some(),
            Mode::Volume => self.db.abs() >= 0.05,
            Mode::Mark | Mode::Sign => !self.marks.is_empty(),
            Mode::Play => false,
        }
    }

    fn tx(&self, t: f64) -> f32 { let s = self.track(); s.0 + (t / self.dur.max(MIN)) as f32 * s.2 }
    fn at(&self, x: f32) -> f64 { let s = self.track(); ((x - s.0) / s.2).clamp(0.0, 1.0) as f64 * self.dur }

    pub fn aspect(&self) -> f32 { self.frame.as_ref().map_or(16.0 / 9.0, |f| f.width() as f32 / f.height().max(1) as f32) }

    /// где на окне лежит кадр (вписан в область просмотра)
    fn frame_rect(&self) -> R {
        let p = self.preview();
        let Some(f) = &self.frame else { return p };
        let s = (p.2 / f.width() as f32).min(p.3 / f.height() as f32);
        let (w, h) = (f.width() as f32 * s, f.height() as f32 * s);
        (p.0 + (p.2 - w) / 2.0, p.1 + (p.3 - h) / 2.0, w, h)
    }

    pub fn set_frame(&mut self, map: Pixmap) {
        let first = self.frame.is_none();
        self.frame = Some(map);
        if first && self.mode == Mode::Crop { self.crop = [0.0, 0.0, 1.0, 1.0]; }
    }

    fn set_ratio(&mut self, i: usize) {
        self.ratio = i;
        let r = RATIOS[i].1;
        if r > 0.0 {
            let a = self.aspect();
            let (w, h) = if a >= r { (r / a, 1.0) } else { (1.0, a / r) };
            self.crop = [(1.0 - w) / 2.0, (1.0 - h) / 2.0, w, h];
        }
    }

    pub fn crop_px(&self) -> R {
        let f = self.frame_rect();
        (f.0 + self.crop[0] * f.2, f.1 + self.crop[1] * f.3, self.crop[2] * f.2, self.crop[3] * f.3)
    }

    /// точка окна -> доли кадра
    fn norm(&self, x: f32, y: f32) -> (f32, f32) {
        let f = self.frame_rect();
        (((x - f.0) / f.2).clamp(0.0, 1.0), ((y - f.1) / f.3).clamp(0.0, 1.0))
    }

    /// перемотка: при воспроизведении оно останавливается и продолжается после отпускания
    fn begin_scrub(&mut self) {
        self.drag = Drag::Scrub;
        if self.playing { self.stop_req = true; self.resume = true; }
    }

    pub fn down(&mut self, x: f32, y: f32) -> Option<Cmd> {
        if inside(self.close(), x, y) { return Some(Cmd::Close); }
        if self.mode != Mode::Play {
            if inside(self.cancel(), x, y) { return Some(Cmd::Close); }
            if inside(self.save(), x, y) { return self.can_save().then_some(Cmd::Save); }
            if inside(self.undo_btn(), x, y) { self.undo(); return None; }
            if inside(self.redo_btn(), x, y) { self.redo(); return None; }
        }
        match self.mode {
            Mode::Trim | Mode::Play => {
                if inside(self.play_btn(), x, y) { return Some(Cmd::Play); }
                let s = self.strip();
                if self.dur > 0.0 && inside((s.0 - 12.0, s.1 - 8.0, s.2 + 24.0, s.3 + 16.0), x, y) {
                    let (a, b) = (self.tx(self.start), self.tx(self.end));
                    // у ручек обрезка (воспроизведение не прерывается), между ними - перемотка, как в плеере
                    if self.mode == Mode::Trim && (x - a).abs() <= 12.0 && (x - a).abs() <= (x - b).abs() { self.push_hist(); self.drag = Drag::Start; }
                    else if self.mode == Mode::Trim && (x - b).abs() <= 12.0 { self.push_hist(); self.drag = Drag::End; }
                    else { self.begin_scrub(); }
                    self.moved(x, y);
                }
            }
            Mode::Crop => {
                if self.video {
                    if inside(self.play_btn(), x, y) { return Some(Cmd::Play); }
                    let t = self.track();
                    if self.dur > 0.0 && inside((t.0 - 8.0, t.1, t.2 + 16.0, t.3), x, y) { self.begin_scrub(); self.moved(x, y); return None; }
                }
                for i in 0..RATIOS.len() { if inside(self.chip(i), x, y) { self.push_hist(); self.set_ratio(i); return None; } }
                if self.frame.is_some() {
                    let (l, t, w, h) = self.crop_px();
                    let (r, b) = (l + w, t + h);
                    let c = self.crop;
                    // углы: противоположный угол остаётся на месте
                    let corners = [((l, t), (c[0] + c[2], c[1] + c[3])), ((r, t), (c[0], c[1] + c[3])), ((r, b), (c[0], c[1])), ((l, b), (c[0] + c[2], c[1]))];
                    self.drag = match corners.iter().find(|((cx, cy), _)| (x - cx).hypot(y - cy) <= 16.0) {
                        Some((_, anchor)) => Drag::Corner(anchor.0, anchor.1),
                        None if inside((l, t, w, h), x, y) => Drag::Shift(x, y, c),
                        None => Drag::None,
                    };
                    if !matches!(self.drag, Drag::None) { self.push_hist(); }
                }
            }
            Mode::Volume => {
                if inside(self.play_btn(), x, y) { return Some(Cmd::Play); }
                if inside(self.slider(), x, y) { self.push_hist(); self.drag = Drag::Vol; self.moved(x, y); }
            }
            Mode::Sign => {
                // листание страниц: «‹» и «›»
                for (i, step) in [(0usize, -1i32), (1, 1)] {
                    if inside(self.sign_chip(i), x, y) {
                        let to = (self.page as i32 + step).clamp(0, self.pages as i32 - 1) as usize;
                        if to != self.page { self.page = to; self.frame = None; self.cur = None; self.reload = Some(to); }
                        return None;
                    }
                }
                // перо: свободное рисование (4) или прямая линия (5)
                for i in 2..4 { if inside(self.sign_chip(i), x, y) { self.tool = i + 2; return None; } }
                for i in 0..MARK_COLORS.len() { let (cx, cy) = self.dot(i); if (x - cx).hypot(y - cy) <= 15.0 { self.color = i; return None; } }
                if self.frame.is_some() && inside(self.frame_rect(), x, y) {
                    self.cur = Some(Mark { tool: self.tool as u8, color: MARK_COLORS[self.color], pts: vec![self.norm(x, y)], page: self.page as u16 });
                    self.drag = Drag::Draw;
                }
            }
            Mode::Mark => {
                for i in 0..TOOLS.len() { if inside(self.chip(i), x, y) { self.tool = i; return None; } }
                for i in 0..MARK_COLORS.len() { let (cx, cy) = self.dot(i); if (x - cx).hypot(y - cy) <= 15.0 { self.color = i; return None; } }
                if self.frame.is_some() && inside(self.frame_rect(), x, y) {
                    self.cur = Some(Mark { tool: self.tool as u8, color: MARK_COLORS[self.color], pts: vec![self.norm(x, y)], page: 0 });
                    self.drag = Drag::Draw;
                }
            }
        }
        None
    }

    /// true, если вид изменился
    pub fn moved(&mut self, x: f32, y: f32) -> bool {
        match self.drag {
            Drag::None => false,
            Drag::Start => { self.start = self.at(x).min(self.end - MIN).max(0.0); self.sel = 0; if !self.playing { self.pos = self.start; self.want = Some(self.pos); } true }
            Drag::End => { self.end = self.at(x).max(self.start + MIN).min(self.dur); self.sel = 1; if !self.playing { self.pos = (self.end - 0.05).max(self.start); self.want = Some(self.pos); } true }
            Drag::Scrub => { self.pos = self.at(x).clamp(self.start, self.end); self.want = Some(self.pos); true }
            Drag::Corner(ax, ay) => {
                let m = self.norm(x, y);
                let r = RATIOS[self.ratio].1;
                self.crop = resize((ax, ay), m, (r > 0.0).then_some(r), self.aspect());
                true
            }
            Drag::Shift(x0, y0, c) => {
                let f = self.frame_rect();
                let (dx, dy) = ((x - x0) / f.2, (y - y0) / f.3);
                self.crop = [(c[0] + dx).clamp(0.0, 1.0 - c[2]), (c[1] + dy).clamp(0.0, 1.0 - c[3]), c[2], c[3]];
                true
            }
            Drag::Vol => {
                let v = ((x - TRACK.0) / TRACK.1 * 40.0 - 20.0).clamp(-20.0, 20.0);
                let old = self.db;
                self.db = (v * 2.0).round() / 2.0;
                if self.playing && (self.db - old).abs() > 0.01 { self.restart_audio = true; }
                true
            }
            Drag::Draw => {
                let p = self.norm(x, y);
                if let Some(m) = self.cur.as_mut() {
                    if matches!(m.tool, 0 | 3 | 4) { if m.pts.last().is_none_or(|l| (l.0 - p.0).hypot(l.1 - p.1) > 0.002) { m.pts.push(p); } }
                    else { m.pts.truncate(1); m.pts.push(p); }
                }
                true
            }
        }
    }

    pub fn up(&mut self) {
        if let (Drag::Draw, Some(mut m)) = (self.drag, self.cur.take()) {
            // одиночный клик пером оставляет точку, стрелка и рамка без движения не создаются
            if m.pts.len() == 1 && matches!(m.tool, 0 | 4) { let p = m.pts[0]; m.pts.push(p); }
            if m.pts.len() >= 2 { self.push_hist(); self.marks.push(m); }
        }
        self.drag = Drag::None;
    }

    pub fn key(&mut self, vk: u16, shift: bool, ctrl: bool) -> Option<Cmd> {
        match vk {
            0x1B => Some(Cmd::Close),
            0x0D => self.can_save().then_some(Cmd::Save),
            0x20 if matches!(self.mode, Mode::Trim | Mode::Volume | Mode::Play) || (self.mode == Mode::Crop && self.video) => Some(Cmd::Play),
            // Ctrl+Z - шаг назад, Ctrl+Y или Ctrl+U (или Ctrl+Shift+Z) - шаг вперёд
            0x5A if ctrl && shift => { self.redo(); None }
            0x5A if ctrl => { self.undo(); None }
            0x59 | 0x55 if ctrl => { self.redo(); None }
            0x25 | 0x27 if self.mode == Mode::Volume => {
                let step = if shift { 2.0 } else { 0.5 } * if vk == 0x25 { -1.0 } else { 1.0 };
                self.push_hist();
                let old = self.db;
                self.db = (self.db + step).clamp(-20.0, 20.0);
                if self.playing && self.db != old { self.restart_audio = true; }
                None
            }
            0x25 | 0x27 if self.mode == Mode::Trim && self.dur > 0.0 => {
                let step = if shift { 1.0 } else { 0.1 } * if vk == 0x25 { -1.0 } else { 1.0 };
                self.push_hist();
                if self.sel == 0 { self.start = (self.start + step).clamp(0.0, self.end - MIN); } else { self.end = (self.end + step).clamp(self.start + MIN, self.dur); }
                if !self.playing { self.pos = if self.sel == 0 { self.start } else { (self.end - 0.05).max(self.start) }; self.want = Some(self.pos); }
                None
            }
            _ => None,
        }
    }

    // ---------- рисование ----------

    pub fn render(&self, font: &FontVec, palette: usize, accent: (u8, u8, u8), body: u8) -> Pixmap {
        let (w, h) = (W as u32, self.height() as u32);
        let mut map = Pixmap::new(w, h).expect("pixmap");
        let (base, ink) = colors(palette);
        let soft = |a: u8| [ink[0], ink[1], ink[2], a];
        let dark = [24, 14, 4, 255];
        fill(&mut map, rrect(0.0, 0.0, W, h as f32, 14.0), paint(base.0, base.1, base.2, body.max(200).saturating_add(10)));
        stroke(&mut map, rrect(0.5, 0.5, W - 1.0, h as f32 - 1.0, 14.0), paint(ink[0], ink[1], ink[2], 46), 1.2);
        let name = self.file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let label = match self.mode { Mode::Trim => "Обрезать", Mode::Crop => "Кадр", Mode::Volume => "Громкость", Mode::Mark => "Рисовать", Mode::Play => "Плеер", Mode::Sign => "Подпись" };
        text_at(&mut map, font, &format!("{} · {}", t(label), name), 20.0, 22.0, 15.0, ink, 640.0, false);
        let c = self.close();
        let mut cross = PathBuilder::new();
        cross.move_to(c.0 + 8.0, c.1 + 8.0); cross.line_to(c.0 + 20.0, c.1 + 20.0);
        cross.move_to(c.0 + 20.0, c.1 + 8.0); cross.line_to(c.0 + 8.0, c.1 + 20.0);
        if let Some(p) = cross.finish() { map.stroke_path(&p, &paint(ink[0], ink[1], ink[2], 190), &Stroke { width: 2.0, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None); }

        let button = |map: &mut Pixmap, r: R, label: &str, on: bool, primary: bool| {
            let (bg, fg) = if primary || on { (paint(accent.0, accent.1, accent.2, 255), dark) } else { (paint(ink[0], ink[1], ink[2], 30), ink) };
            fill(map, rrect(r.0, r.1, r.2, r.3, 10.0), bg);
            text(map, font, label, r.0 + r.2 / 2.0, r.1 + r.3 / 2.0, 14.0, fg, r.2 - 12.0);
        };
        // кнопка со значком: треугольник - играть, две палочки - пауза
        let play = |map: &mut Pixmap, r: R, on: bool| {
            let (bg, fg) = if on { (paint(accent.0, accent.1, accent.2, 255), paint(24, 14, 4, 255)) } else { (paint(ink[0], ink[1], ink[2], 30), paint(ink[0], ink[1], ink[2], 255)) };
            fill(map, rrect(r.0, r.1, r.2, r.3, 10.0), bg);
            let (cx, cy) = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
            let mut b = PathBuilder::new();
            if on {
                for dx in [-6.0, 2.0] { if let Some(rect) = Rect::from_xywh(cx + dx, cy - 8.0, 4.0, 16.0) { b.push_rect(rect); } }
            } else { b.move_to(cx - 5.0, cy - 9.0); b.line_to(cx + 8.0, cy); b.line_to(cx - 5.0, cy + 9.0); b.close(); }
            if let Some(p) = b.finish() { map.fill_path(&p, &fg, FillRule::Winding, Transform::identity(), None); }
        };
        if self.mode != Mode::Play {
            button(&mut map, self.save(), &t("Сохранить"), false, true);
            button(&mut map, self.cancel(), &t("Отмена"), false, false);
            curved(&mut map, self.undo_btn(), false, !self.hist.is_empty(), ink);
            curved(&mut map, self.redo_btn(), true, !self.undone.is_empty(), ink);
        }

        let p = self.preview();
        let loading = |map: &mut Pixmap, r: R| text(map, font, &format!("{}…", t("Загрузка")), r.0 + r.2 / 2.0, r.1 + r.3 / 2.0, 15.0, soft(140), 300.0);
        let info_y = self.btn_y() - 18.0;
        match self.mode {
            Mode::Trim | Mode::Play => {
                if !self.audio {
                    fill(&mut map, rrect(p.0, p.1, p.2, p.3, 10.0), paint(0, 0, 0, 120));
                    self.draw_frame(&mut map, p);
                    if self.frame.is_none() { loading(&mut map, p); }
                    else { text_at(&mut map, font, &clock(self.pos), p.0 + 10.0, p.1 + 16.0, 12.0, [255, 255, 255, 200], 100.0, false); }
                }
                self.draw_strip(&mut map, font, base, ink, accent);
                let len = (self.end - self.start).max(0.0);
                if self.mode == Mode::Play {
                    text_at(&mut map, font, &format!("{} / {}", clock(self.pos), clock(self.dur)), 96.0, info_y + 56.0, 14.0, ink, 300.0, false);
                } else {
                    for (i, (label, value)) in [("Начало", self.start), ("Конец", self.end), ("Длина", len)].into_iter().enumerate() {
                        let x = 20.0 + i as f32 * 190.0;
                        text_at(&mut map, font, &t(label), x, info_y, 12.0, soft(140), 70.0, false);
                        text_at(&mut map, font, &clock(value), x + 62.0, info_y, 14.0, ink, 110.0, false);
                    }
                }
                if !self.note.is_empty() { text_at(&mut map, font, &self.note, 590.0, info_y, 12.0, [232, 84, 76, 230], 150.0, false); }
                play(&mut map, self.play_btn(), self.playing);
            }
            Mode::Crop => {
                fill(&mut map, rrect(p.0, p.1, p.2, p.3, 10.0), paint(0, 0, 0, 120));
                self.draw_frame(&mut map, p);
                if self.frame.is_none() { loading(&mut map, p); } else { self.draw_crop(&mut map, accent); }
                if self.frame.is_some() {
                    let size = format!("{:.0}% × {:.0}%", self.crop[2] * 100.0, self.crop[3] * 100.0);
                    if self.video { text_at(&mut map, font, &size, p.0 + p.2 - 110.0, p.1 + 16.0, 12.0, [255, 255, 255, 210], 100.0, false); }
                    else { text_at(&mut map, font, &size, 20.0, info_y, 13.0, soft(170), 400.0, false); }
                }
                if self.video {
                    text_at(&mut map, font, &clock(self.pos), p.0 + 10.0, p.1 + 16.0, 12.0, [255, 255, 255, 210], 100.0, false);
                    play(&mut map, self.play_btn(), self.playing);
                    let t = self.track();
                    fill(&mut map, rrect(t.0, t.1 + t.3 / 2.0 - 3.0, t.2, 6.0, 3.0), paint(ink[0], ink[1], ink[2], 50));
                    let x = self.tx(self.pos.clamp(0.0, self.dur));
                    fill(&mut map, rrect(t.0, t.1 + t.3 / 2.0 - 3.0, (x - t.0).max(0.0), 6.0, 3.0), paint(accent.0, accent.1, accent.2, 255));
                    for (w, a, c) in [(5.0, 90u8, 0u8), (2.0, 255, 255)] { if let Some(r) = Rect::from_xywh(x - w / 2.0, t.1 + 2.0, w, t.3 - 4.0) { fillr(&mut map, r, &paint(c, c, c, a), None); } }
                }
                for (i, (label, _)) in RATIOS.iter().enumerate() { button(&mut map, self.chip(i), &t(label), self.ratio == i, false); }
            }
            Mode::Volume => {
                let sign = if self.db > 0.0 { "+" } else { "" };
                text(&mut map, font, &format!("{sign}{:.1} {}", self.db, t("дБ")), W / 2.0, 66.0, 30.0, ink, 400.0);
                let (x0, wd) = TRACK;
                // шкала как у микшера: зелёный - запас, жёлтый - громко, красный - риск искажений
                let zero = x0 + wd / 2.0;
                let knob = x0 + (self.db + 20.0) / 40.0 * wd;
                fill_shape(&mut map, rrect(x0, 116.0, wd, 10.0, 5.0), meter_paint(x0, x0 + wd, 60), None);
                if let Some(mask) = clip_rect(&map, zero.min(knob), 100.0, (knob - zero).abs().max(1.0), 40.0) { fill_shape(&mut map, rrect(x0, 116.0, wd, 10.0, 5.0), meter_paint(x0, x0 + wd, 255), Some(&mask)); }
                if let Some(r) = Rect::from_xywh(zero - 1.0, 111.0, 2.0, 20.0) { fillr(&mut map, r, &paint(ink[0], ink[1], ink[2], 160), None); }
                for (i, v) in [-20, -10, 0, 10, 20].iter().enumerate() {
                    let x = x0 + i as f32 * wd / 4.0;
                    text(&mut map, font, &if *v == 0 { format!("0 · {}", t("Оригинал")) } else { format!("{v}") }, x, 146.0, 12.0, soft(130), 120.0);
                }
                if let Some(c) = PathBuilder::from_circle(knob, 121.0, 12.0) {
                    map.fill_path(&c, &paint(255, 255, 255, 255), FillRule::Winding, Transform::identity(), None);
                    map.stroke_path(&c, &paint(0, 0, 0, 90), &Stroke { width: 1.5, ..Stroke::default() }, Transform::identity(), None);
                }
                // измеритель: текущая громкость во время игры, пик файла в покое
                let (peak, n) = (self.peaks_abs.iter().cloned().fold(0.0, f32::max), self.peaks_abs.len());
                let now = if self.playing && n > 0 { self.peaks_abs[((self.pos / self.dur.max(0.1)) as f32 * n as f32) as usize % n] } else { peak };
                let dbfs = if now > 0.0001 { 20.0 * now.log10() + self.db } else { -60.0 };
                let (mx, my, mw) = (40.0, 176.0, 680.0);
                let segs = 54;
                for i in 0..segs {
                    let level = -48.0 + (i as f32 + 1.0) * 54.0 / segs as f32;
                    let c = if level < -12.0 { (52, 199, 110) } else if level < -3.0 { (245, 200, 50) } else { (235, 64, 64) };
                    let a = if level <= dbfs { 255 } else { 45 };
                    if let Some(r) = Rect::from_xywh(mx + i as f32 * mw / segs as f32, my, mw / segs as f32 - 2.0, 14.0) { fillr(&mut map, r, &paint(c.0, c.1, c.2, a), None); }
                }
                let top = 20.0 * peak.max(0.0001).log10() + self.db;
                let clip = top > 0.0;
                text_at(&mut map, font, &format!("{} {:.1} {}", t("Пик"), top, t("дБ")), 40.0, 212.0, 13.0, if clip { [235, 64, 64, 255] } else { soft(170) }, 300.0, false);
                if clip { text_at(&mut map, font, &t("Клиппинг"), 200.0, 212.0, 13.0, [235, 64, 64, 255], 200.0, false); }
                if !self.note.is_empty() { text_at(&mut map, font, &self.note, 330.0, 212.0, 12.0, [232, 84, 76, 230], 300.0, false); }
                play(&mut map, self.play_btn(), self.playing);
            }
            Mode::Mark | Mode::Sign => {
                fill(&mut map, rrect(p.0, p.1, p.2, p.3, 10.0), paint(0, 0, 0, 120));
                self.draw_frame(&mut map, p);
                if self.frame.is_none() { loading(&mut map, p); }
                else {
                    let mask = clip(&map, rrect(p.0, p.1, p.2, p.3, 10.0));
                    let all: Vec<&Mark> = self.marks.iter().chain(self.cur.iter()).filter(|m| m.page as usize == self.page).collect();
                    draw_marks(&mut map, &all, self.frame_rect(), mask.as_ref());
                }
                if self.mode == Mode::Sign {
                    button(&mut map, self.sign_chip(0), "‹", false, false);
                    button(&mut map, self.sign_chip(1), "›", false, false);
                    text_at(&mut map, font, &format!("{} {}/{}", t("Стр."), self.page + 1, self.pages), 116.0, self.sign_chip(0).1 + 8.0, 14.0, ink, 76.0, false);
                    button(&mut map, self.sign_chip(2), &t("Рисовать"), self.tool == 4, false);
                    button(&mut map, self.sign_chip(3), &t("Линия"), self.tool == 5, false);
                    if !self.note.is_empty() { text_at(&mut map, font, &self.note, 20.0, p.1 + 8.0, 12.0, [232, 84, 76, 230], 600.0, false); }
                } else {
                    for (i, label) in TOOLS.iter().enumerate() { button(&mut map, self.chip(i), &t(label), self.tool == i, false); }
                }
                for (i, c) in MARK_COLORS.iter().enumerate() {
                    let (cx, cy) = self.dot(i);
                    if let Some(circle) = PathBuilder::from_circle(cx, cy, 11.0) {
                        map.fill_path(&circle, &paint(c[0], c[1], c[2], 255), FillRule::Winding, Transform::identity(), None);
                        let on = self.color == i;
                        map.stroke_path(&circle, &if on { paint(accent.0, accent.1, accent.2, 255) } else { paint(ink[0], ink[1], ink[2], 90) }, &Stroke { width: if on { 3.5 } else { 1.5 }, ..Stroke::default() }, Transform::identity(), None);
                    }
                }
            }
        }
        // почти невидимые пиксели: окно ловит мышь на всей площади
        for px in map.pixels_mut() { if px.alpha() == 0 { *px = PremultipliedColorU8::from_rgba(0, 0, 0, 1).expect("alpha"); } }
        map
    }

    fn draw_frame(&self, map: &mut Pixmap, p: R) {
        let Some(f) = &self.frame else { return };
        let fr = self.frame_rect();
        let s = fr.2 / f.width() as f32;
        let mask = clip(map, rrect(p.0, p.1, p.2, p.3, 10.0));
        map.draw_pixmap(0, 0, f.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() }, Transform::from_row(s, 0.0, 0.0, s, fr.0, fr.1), mask.as_ref());
    }

    fn draw_crop(&self, map: &mut Pixmap, accent: (u8, u8, u8)) {
        let f = self.frame_rect();
        let (l, t, w, h) = self.crop_px();
        let mut b = PathBuilder::new();
        for r in [f, (l, t, w, h)] { if let Some(rect) = Rect::from_xywh(r.0, r.1, r.2, r.3) { b.push_rect(rect); } }
        if let Some(p) = b.finish() { map.fill_path(&p, &paint(0, 0, 0, 150), FillRule::EvenOdd, Transform::identity(), None); }
        let mut grid = PathBuilder::new();
        for i in 1..3 {
            let k = i as f32 / 3.0;
            grid.move_to(l + w * k, t); grid.line_to(l + w * k, t + h);
            grid.move_to(l, t + h * k); grid.line_to(l + w, t + h * k);
        }
        if let Some(p) = grid.finish() { map.stroke_path(&p, &paint(255, 255, 255, 70), &Stroke { width: 1.2, ..Stroke::default() }, Transform::identity(), None); }
        if let Some(rect) = Rect::from_xywh(l, t, w, h) { map.stroke_path(&PathBuilder::from_rect(rect), &paint(255, 255, 255, 235), &Stroke { width: 2.0, ..Stroke::default() }, Transform::identity(), None); }
        for (cx, cy) in [(l, t), (l + w, t), (l + w, t + h), (l, t + h)] {
            if let Some(c) = PathBuilder::from_circle(cx, cy, 7.0) {
                map.fill_path(&c, &paint(accent.0, accent.1, accent.2, 255), FillRule::Winding, Transform::identity(), None);
                map.stroke_path(&c, &paint(255, 255, 255, 255), &Stroke { width: 2.0, ..Stroke::default() }, Transform::identity(), None);
            }
        }
    }

    fn draw_strip(&self, map: &mut Pixmap, font: &FontVec, base: (u8, u8, u8), ink: [u8; 4], accent: (u8, u8, u8)) {
        let s = self.strip();
        let shape = rrect(s.0, s.1, s.2, s.3, 8.0);
        fill(map, shape.clone(), paint(ink[0], ink[1], ink[2], 22));
        let mask = clip(map, shape);
        if self.audio {
            let n = self.peaks.len();
            let (a, b) = (self.tx(self.start), self.tx(self.end));
            let mut x = s.0 + 2.0;
            while x < s.0 + s.2 - 2.0 && n > 0 {
                let v = self.peaks[(((x - s.0) / s.2) * n as f32) as usize % n];
                let bar = (v * s.3 * 0.9).max(2.0);
                let on = x >= a && x <= b;
                let c = if on { paint(accent.0, accent.1, accent.2, 255) } else { paint(ink[0], ink[1], ink[2], 70) };
                if let Some(r) = Rect::from_xywh(x, s.1 + (s.3 - bar) / 2.0, 2.0, bar) { fillr(map, r, &c, mask.as_ref()); }
                x += 3.0;
            }
            if n == 0 { text(map, font, &format!("{}…", t("Загрузка")), s.0 + s.2 / 2.0, s.1 + s.3 / 2.0, 15.0, [ink[0], ink[1], ink[2], 140], 300.0); }
        } else {
            let n = self.thumbs.len().max(1);
            let cell = s.2 / n as f32;
            for (i, th) in self.thumbs.iter().enumerate() {
                let Some(th) = th else { continue };
                let k = (cell / th.width() as f32).max(s.3 / th.height() as f32);
                let (ox, oy) = (s.0 + i as f32 * cell + (cell - th.width() as f32 * k) / 2.0, s.1 + (s.3 - th.height() as f32 * k) / 2.0);
                let cell_mask = clip_rect(map, s.0 + i as f32 * cell, s.1, cell, s.3);
                map.draw_pixmap(0, 0, th.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() }, Transform::from_row(k, 0.0, 0.0, k, ox, oy), cell_mask.as_ref());
            }
        }
        if self.dur <= 0.0 { return; }
        let (a, b) = (self.tx(self.start), self.tx(self.end));
        // вне выбранного фрагмента строка затемнена
        for (x, w) in [(s.0, a - s.0), (b, s.0 + s.2 - b)] {
            if let Some(r) = Rect::from_xywh(x, s.1, w.max(0.1), s.3) { fillr(map, r, &paint(base.0, base.1, base.2, 185), mask.as_ref()); }
        }
        let acc = paint(accent.0, accent.1, accent.2, 255);
        let trim = self.mode == Mode::Trim;
        if trim { for y in [s.1, s.1 + s.3 - 3.0] { if let Some(r) = Rect::from_xywh(a, y, (b - a).max(1.0), 3.0) { fillr(map, r, &acc, None); } } }
        if trim { for x in [a, b] {
            fill(map, rrect(x - 6.0, s.1 - 5.0, 12.0, s.3 + 10.0, 4.0), paint(accent.0, accent.1, accent.2, 255));
            if let Some(r) = Rect::from_xywh(x - 1.0, s.1 + s.3 / 2.0 - 9.0, 2.0, 18.0) { fillr(map, r, &paint(24, 14, 4, 200), None); }
        } }
        // момент, который сейчас виден в просмотре: белая линия поверх всего
        let px = self.tx(self.pos.clamp(0.0, self.dur));
        for (w, a) in [(5.0, 90), (2.0, 255)] {
            if let Some(r) = Rect::from_xywh(px - w / 2.0, s.1 - 7.0, w, s.3 + 14.0) { fillr(map, r, &paint(if a == 90 { 0 } else { 255 }, if a == 90 { 0 } else { 255 }, if a == 90 { 0 } else { 255 }, a), None); }
        }
    }
}

/// пометки поверх прямоугольника r (доли кадра -> пиксели); толщина зависит от ширины кадра
pub fn draw_marks(map: &mut Pixmap, marks: &[&Mark], r: R, mask: Option<&Mask>) {
    for m in marks {
        let pt = |p: &(f32, f32)| (r.0 + p.0 * r.2, r.1 + p.1 * r.3);
        let mut b = PathBuilder::new();
        let (width, alpha, cap) = match m.tool { 3 => (r.2 * 0.026, 110, LineCap::Butt), 4 | 5 => (r.2 * crate::pdfsign::PEN, 255, LineCap::Round), 1 => (r.2 * 0.006, 255, LineCap::Round), _ => (r.2 * 0.005, 255, LineCap::Round) };
        match m.tool {
            2 => if let (Some(a), Some(c)) = (m.pts.first(), m.pts.last()) {
                let (a, c) = (pt(a), pt(c));
                if let Some(rect) = Rect::from_ltrb(a.0.min(c.0), a.1.min(c.1), a.0.max(c.0).max(a.0.min(c.0) + 1.0), a.1.max(c.1).max(a.1.min(c.1) + 1.0)) { b.push_rect(rect); }
            },
            1 => if let (Some(a), Some(c)) = (m.pts.first(), m.pts.last()) {
                let (a, c) = (pt(a), pt(c));
                b.move_to(a.0, a.1); b.line_to(c.0, c.1);
                let ang = (c.1 - a.1).atan2(c.0 - a.0);
                let head = (r.2 * 0.03).max(10.0);
                for d in [2.6f32, -2.6] { b.move_to(c.0, c.1); b.line_to(c.0 + head * (ang + d).cos(), c.1 + head * (ang + d).sin()); }
            },
            _ => for (i, p) in m.pts.iter().enumerate() { let (x, y) = pt(p); if i == 0 { b.move_to(x, y) } else { b.line_to(x, y) } },
        }
        if let Some(path) = b.finish() {
            map.stroke_path(&path, &paint(m.color[0], m.color[1], m.color[2], alpha), &Stroke { width: width.max(2.0), line_cap: cap, line_join: LineJoin::Round, ..Stroke::default() }, Transform::identity(), mask);
        }
    }
}

/// пометки на полном кадре: возвращает готовую картинку
pub fn export_marks(img: image::DynamicImage, marks: &[Mark]) -> Option<image::DynamicImage> {
    let rgba = img.to_rgba8();
    let mut map = to_pixmap(&rgba)?;
    let all: Vec<&Mark> = marks.iter().collect();
    draw_marks(&mut map, &all, (0.0, 0.0, rgba.width() as f32, rgba.height() as f32), None);
    let mut out = image::RgbaImage::new(rgba.width(), rgba.height());
    for (to, from) in out.pixels_mut().zip(map.pixels()) { let c = from.demultiply(); *to = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]); }
    Some(image::DynamicImage::ImageRgba8(out))
}

fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let k = r * 0.5523;
    let mut b = PathBuilder::new();
    b.move_to(x + r, y); b.line_to(x + w - r, y);
    b.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r); b.line_to(x + w, y + h - r);
    b.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h); b.line_to(x + r, y + h);
    b.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r); b.line_to(x, y + r);
    b.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    b.close();
    b.finish()
}

/// прямоугольник через путь: у tiny-skia быстрый путь для дробных тонких прямоугольников падает
fn fillr(map: &mut Pixmap, r: Rect, p: &Paint, mask: Option<&Mask>) { map.fill_path(&PathBuilder::from_rect(r), p, FillRule::Winding, Transform::identity(), mask); }

/// зелёный - жёлтый - красный вдоль шкалы громкости
fn meter_paint<'a>(x0: f32, x1: f32, alpha: u8) -> Paint<'a> {
    let c = |r: u8, g: u8, b: u8| Color::from_rgba8(r, g, b, alpha);
    let mut p = Paint { anti_alias: true, ..Paint::default() };
    p.shader = LinearGradient::new(Point::from_xy(x0, 0.0), Point::from_xy(x1, 0.0),
        vec![GradientStop::new(0.0, c(52, 199, 110)), GradientStop::new(0.5, c(52, 199, 110)), GradientStop::new(0.64, c(245, 200, 50)), GradientStop::new(0.78, c(240, 130, 40)), GradientStop::new(1.0, c(235, 64, 64))],
        SpreadMode::Pad, Transform::identity()).unwrap_or(Shader::SolidColor(c(52, 199, 110)));
    p
}

fn fill_shape(map: &mut Pixmap, path: Option<Path>, p: Paint, mask: Option<&Mask>) { if let Some(path) = path { map.fill_path(&path, &p, FillRule::Winding, Transform::identity(), mask); } }

/// значок шага назад (изогнутая стрелка снизу вправо, вверх и влево) или вперёд (зеркально)
fn curved(map: &mut Pixmap, r: R, forward: bool, on: bool, ink: [u8; 4]) {
    let (cx, cy) = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    let k = if forward { -1.0 } else { 1.0 };
    fill(map, rrect(r.0, r.1, r.2, r.3, 8.0), paint(ink[0], ink[1], ink[2], if on { 26 } else { 10 }));
    let mut b = PathBuilder::new();
    b.move_to(cx + 7.0 * k, cy + 6.0);
    b.cubic_to(cx + 9.0 * k, cy - 1.0, cx + 5.0 * k, cy - 5.0, cx - 2.0 * k, cy - 5.0);
    b.line_to(cx - 7.0 * k, cy - 5.0);
    b.move_to(cx - 3.0 * k, cy - 10.0); b.line_to(cx - 8.0 * k, cy - 5.0); b.line_to(cx - 3.0 * k, cy);
    if let Some(p) = b.finish() {
        map.stroke_path(&p, &paint(ink[0], ink[1], ink[2], if on { 230 } else { 70 }), &Stroke { width: 2.0, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() }, Transform::identity(), None);
    }
}

fn fill(map: &mut Pixmap, path: Option<Path>, p: Paint) { if let Some(path) = path { map.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None); } }
fn stroke(map: &mut Pixmap, path: Option<Path>, p: Paint, width: f32) { if let Some(path) = path { map.stroke_path(&path, &p, &Stroke { width, ..Stroke::default() }, Transform::identity(), None); } }
fn clip(map: &Pixmap, path: Option<Path>) -> Option<Mask> {
    let mut m = Mask::new(map.width(), map.height())?;
    m.fill_path(&path?, FillRule::Winding, true, Transform::identity());
    Some(m)
}
fn clip_rect(map: &Pixmap, x: f32, y: f32, w: f32, h: f32) -> Option<Mask> { clip(map, Some(PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?))) }

/// картинка из ffmpeg или файла -> pixmap с предумноженной прозрачностью
pub fn to_pixmap(img: &image::RgbaImage) -> Option<Pixmap> {
    let mut map = Pixmap::new(img.width(), img.height())?;
    for (to, from) in map.pixels_mut().iter_mut().zip(img.pixels()) { *to = ColorU8::from_rgba(from[0], from[1], from[2], from[3]).premultiply(); }
    Some(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_text() {
        assert_eq!(clock(5.24), "0:05.2");
        assert_eq!(clock(75.0), "1:15.0");
        assert_eq!(clock(3725.5), "1:02:05.5");
    }

    #[test]
    fn square_keeps_ratio_and_stays_inside() {
        let r = resize((0.2, 0.2), (1.5, 0.9), Some(1.0), 16.0 / 9.0);
        assert!((r[2] * 16.0 / 9.0 / r[3] - 1.0).abs() < 1e-3);
        assert!(r[0] >= 0.0 && r[0] + r[2] <= 1.0001 && r[1] + r[3] <= 1.0001);
        let free = resize((0.5, 0.5), (0.1, 0.2), None, 1.0);
        assert!((free[0] - 0.1).abs() < 1e-6 && (free[1] - 0.2).abs() < 1e-6 && (free[2] - 0.4).abs() < 1e-6);
    }

    #[test]
    fn handles_trim_and_middle_scrubs() {
        let mut e = Ed::new(1, "a.mp4".into(), Mode::Trim, 1);
        e.dur = 100.0; e.end = 100.0;
        let s = e.strip();
        e.down(s.0 + 1.0, s.1 + 10.0);
        e.moved(s.0 + s.2 * 0.3, s.1 + 10.0);
        assert!((e.start - 30.0).abs() < 0.5 && (e.pos - e.start).abs() < 1e-9);
        e.up();
        e.down(s.0 + s.2 * 0.6, s.1 + 10.0);
        assert!((e.pos - 60.0).abs() < 0.5 && (e.start - 30.0).abs() < 0.5);
        e.moved(s.0 + s.2 * 0.1, s.1 + 10.0);
        assert!((e.pos - e.start).abs() < 1e-9, "перемотка не выходит за выбранный фрагмент");
    }

    #[test]
    fn undo_redo_everywhere() {
        let mut e = Ed::new(1, "a.mp4".into(), Mode::Trim, 1);
        e.dur = 100.0; e.end = 100.0;
        let s = e.strip();
        e.down(s.0 + 1.0, s.1 + 10.0);
        e.moved(s.0 + s.2 * 0.3, s.1 + 10.0);
        e.up();
        assert!((e.start - 30.0).abs() < 0.5);
        e.key(0x5A, false, true);
        assert!(e.start < 0.01, "Ctrl+Z возвращает начало");
        e.key(0x55, false, true);
        assert!((e.start - 30.0).abs() < 0.5, "Ctrl+U возвращает правку");
        let mut c = Ed::new(2, "a.png".into(), Mode::Crop, 0);
        let mut img = Pixmap::new(400, 200).unwrap();
        img.fill(Color::WHITE);
        c.set_frame(img);
        c.down(c.chip(1).0 + 5.0, c.chip(1).1 + 5.0);
        assert!(c.ratio == 1);
        c.down(c.undo_btn().0 + 5.0, c.undo_btn().1 + 5.0);
        assert!(c.ratio == 0 && c.crop == [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn editing_handles_keeps_playing() {
        let mut e = Ed::new(1, "a.mp4".into(), Mode::Trim, 1);
        e.dur = 100.0; e.end = 100.0; e.playing = true; e.pos = 40.0;
        let s = e.strip();
        e.down(s.0 + s.2 - 1.0, s.1 + 10.0);
        e.moved(s.0 + s.2 * 0.8, s.1 + 10.0);
        assert!(!e.stop_req && (e.pos - 40.0).abs() < 1e-9 && e.want.is_none() && (e.end - 80.0).abs() < 0.5);
        e.up();
        e.down(s.0 + s.2 * 0.5, s.1 + 10.0);
        assert!(e.stop_req && e.resume, "перемотка останавливает и затем продолжает");
        let mut v = Ed::new(2, "a.mp3".into(), Mode::Volume, 2);
        v.playing = true;
        v.down(465.0, 120.0);
        assert!(v.restart_audio && !v.stop_req);
    }

    #[test]
    fn crop_ratio_chip_makes_square() {
        let mut e = Ed::new(1, "a.png".into(), Mode::Crop, 0);
        let mut img = Pixmap::new(400, 200).unwrap();
        img.fill(Color::WHITE);
        e.set_frame(img);
        e.set_ratio(1);
        assert!((e.crop[2] * 400.0 - e.crop[3] * 200.0).abs() < 1e-3);
    }

    #[test]
    fn volume_slider_and_marks() {
        let mut e = Ed::new(1, "a.mp3".into(), Mode::Volume, 2);
        e.down(465.0, 120.0);
        assert!((e.db - 5.0).abs() < 0.01);
        e.up();
        let mut m = Ed::new(2, "a.png".into(), Mode::Mark, 0);
        let mut img = Pixmap::new(400, 200).unwrap();
        img.fill(Color::WHITE);
        m.set_frame(img);
        m.tool = 2;
        let f = m.frame_rect();
        m.down(f.0 + 10.0, f.1 + 10.0);
        m.moved(f.0 + 100.0, f.1 + 60.0);
        m.up();
        assert_eq!(m.marks.len(), 1);
        let out = export_marks(image::DynamicImage::new_rgb8(100, 50), &m.marks).unwrap();
        assert_eq!((out.width(), out.height()), (100, 50));
        m.key(0x5A, false, true);
        assert!(m.marks.is_empty());
    }

    #[test]
    fn renders_all_modes() {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        let mut sheet = Pixmap::new(W as u32 * 3, 1120).unwrap();
        sheet.fill(Color::from_rgba8(70, 100, 130, 255));
        let modes = [(Mode::Trim, 2), (Mode::Trim, 1), (Mode::Crop, 1), (Mode::Volume, 2), (Mode::Mark, 0), (Mode::Play, 1)];
        for (i, (mode, kind)) in modes.into_iter().enumerate() {
            let mut e = Ed::new(1, "Клип.mp4".into(), mode, kind);
            e.dur = 90.0; e.start = 12.0; e.end = 61.0; e.pos = 30.0; e.db = 4.5; e.playing = i == 1 || i == 3;
            e.peaks_abs = (0..240).map(|k| ((k as f32 * 0.21).sin().abs() * 0.6 + 0.1)).collect();
            e.peaks = (0..300).map(|k| ((k as f32 * 0.37).sin().abs() * 0.8 + 0.1)).collect();
            let mut frame = Pixmap::new(640, 360).unwrap();
            frame.fill(Color::from_rgba8(180, 120, 60, 255));
            e.thumbs = (0..12).map(|k| { let mut p = Pixmap::new(160, 90).unwrap(); p.fill(Color::from_rgba8(40 + k * 15, 90, 160, 255)); Some(p) }).collect();
            e.set_frame(frame);
            if mode == Mode::Crop { e.set_ratio(2); e.crop = [0.2, 0.1, 0.6, 0.6]; }
            if mode == Mode::Mark {
                e.marks = vec![Mark { tool: 0, color: MARK_COLORS[0], pts: vec![(0.1, 0.2), (0.3, 0.5), (0.5, 0.3)], page: 0 }, Mark { tool: 1, color: MARK_COLORS[1], pts: vec![(0.6, 0.2), (0.9, 0.6)], page: 0 },
                    Mark { tool: 2, color: MARK_COLORS[2], pts: vec![(0.2, 0.6), (0.5, 0.9)], page: 0 }, Mark { tool: 3, color: MARK_COLORS[3], pts: vec![(0.1, 0.8), (0.9, 0.85)], page: 0 }];
                e.tool = 1; e.color = 1;
            }
            let one = e.render(&font, 4, (240, 122, 28), 150);
            sheet.draw_pixmap(((i % 3) as u32 * W as u32) as i32, (i / 3) as i32 * 560, one.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        sheet.save_png("/tmp/preview_editor.png").unwrap();
    }

    #[test]
    fn sign_freehand_keeps_all_points_and_line_mode_is_straight() {
        let mut e = Ed::new(1, "a.pdf".into(), Mode::Sign, 4);
        let mut page = Pixmap::new(595, 842).unwrap();
        page.fill(Color::WHITE);
        e.set_frame(page);
        let f = e.frame_rect();
        e.down(f.0 + f.2 * 0.2, f.1 + f.3 * 0.5);
        for k in 1..30 { e.moved(f.0 + f.2 * (0.2 + k as f32 * 0.01), f.1 + f.3 * (0.5 + (k as f32 * 0.4).sin() * 0.03)); }
        e.up();
        assert!(e.marks[0].pts.len() > 10, "свободное рисование должно хранить путь");
        // режим «Линия»: всегда два конца
        let c = e.sign_chip(3);
        e.down(c.0 + 5.0, c.1 + 5.0);
        assert_eq!(e.tool, 5);
        e.down(f.0 + f.2 * 0.2, f.1 + f.3 * 0.2);
        for k in 1..30 { e.moved(f.0 + f.2 * (0.2 + k as f32 * 0.01), f.1 + f.3 * (0.2 + (k as f32 * 0.4).sin() * 0.03)); }
        e.up();
        assert_eq!((e.marks[1].tool, e.marks[1].pts.len()), (5, 2));
    }

    #[test]
    fn sign_pages_and_strokes() {
        let mut e = Ed::new(1, "a.pdf".into(), Mode::Sign, 4);
        e.pages = 3;
        let mut page = Pixmap::new(595, 842).unwrap();
        page.fill(Color::WHITE);
        e.set_frame(page);
        let f = e.frame_rect();
        // штрих на первой странице
        e.down(f.0 + f.2 * 0.3, f.1 + f.3 * 0.6);
        e.moved(f.0 + f.2 * 0.5, f.1 + f.3 * 0.65);
        e.up();
        assert_eq!(e.marks.len(), 1);
        assert_eq!((e.marks[0].tool, e.marks[0].page), (4, 0));
        // «›» листает и просит подгрузить страницу; пока её нет, рисовать нельзя
        let next = e.sign_chip(1);
        e.down(next.0 + 5.0, next.1 + 5.0);
        assert_eq!((e.page, e.reload), (1, Some(1)));
        assert!(e.frame.is_none());
        e.down(f.0 + 40.0, f.1 + 40.0);
        e.up();
        assert_eq!(e.marks.len(), 1);
        let mut second = Pixmap::new(595, 842).unwrap();
        second.fill(Color::WHITE);
        e.set_frame(second);
        e.down(f.0 + f.2 * 0.2, f.1 + f.3 * 0.2);
        e.up();
        assert_eq!((e.marks.len(), e.marks[1].page), (2, 1));
        // «‹» не уходит ниже первой страницы
        let prev = e.chip(0);
        e.down(prev.0 + 5.0, prev.1 + 5.0);
        e.down(prev.0 + 5.0, prev.1 + 5.0);
        assert_eq!(e.page, 0);
        assert!(e.can_save());
    }

    #[test]
    fn preview_sign() {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let font = FontVec::try_from_vec(bytes).unwrap();
        let mut e = Ed::new(1, "Договор.pdf".into(), Mode::Sign, 4);
        e.pages = 3;
        let mut page = Pixmap::new(595, 842).unwrap();
        page.fill(Color::WHITE);
        e.set_frame(page);
        e.marks = vec![Mark { tool: 4, color: MARK_COLORS[3], pts: (0..40).map(|k| (0.25 + k as f32 * 0.012, 0.7 + (k as f32 * 0.5).sin() * 0.02)).collect(), page: 0 }];
        e.render(&font, 4, (240, 122, 28), 150).save_png("/tmp/preview_sign.png").unwrap();
    }
}
