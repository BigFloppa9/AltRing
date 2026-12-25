//! мини-редактор: обрезка по времени (видео, аудио) и кадрирование рамкой (фото, видео)
use crate::{draw::{colors, paint, text, text_at}, items::t};
use ab_glyph::FontVec;
use std::{path::PathBuf, process::Child, time::Instant};
use tiny_skia::*;

pub const W: f32 = 760.0;
const MIN: f64 = 0.1;
/// 0 - свободно, дальше соотношения сторон
const RATIOS: [(&str, f32); 5] = [("Свободно", 0.0), ("1:1", 1.0), ("16:9", 16.0 / 9.0), ("9:16", 9.0 / 16.0), ("4:3", 4.0 / 3.0)];
/// инструменты «Рисовать»: номер метки и название (4 и 5 - перо подписи PDF)
const MARK_TOOLS: [(u8, &str); 7] = [(0, "Перо"), (1, "Стрелка"), (2, "Прямоугольник"), (6, "Круг"), (3, "Маркер"), (7, "Текст"), (8, "Скрыть")];
pub const MARK_COLORS: [[u8; 3]; 6] = [[235, 72, 72], [250, 204, 40], [255, 255, 255], [60, 140, 245], [48, 190, 120], [20, 20, 20]];
const TRACK: (f32, f32) = (40.0, 680.0);

type R = (f32, f32, f32, f32);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode { Trim, Crop, Volume, Mark, Play, Sign }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd { Close, Save(Save), Play, Maximize, Minimize }

/// куда уходит результат: копия рядом, на место исходного, в буфер обмена
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Save { Copy, Replace, Clip }

/// настройка «Заменять оригинал»: что делает основная кнопка сохранения и Enter
pub static REPLACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn default_save() -> Save { if REPLACE.load(std::sync::atomic::Ordering::Relaxed) { Save::Replace } else { Save::Copy } }

/// пометка: инструмент (0 перо, 1 стрелка, 2 прямоугольник, 3 маркер, 4 перо подписи, 5 линия подписи, 6 круг, 7 текст, 8 скрытие мозаикой),
/// цвет, точки в долях кадра, страница PDF; fill - сплошная заливка, text - надпись, live - надпись набирается сейчас
#[derive(Clone, Debug, Default)]
pub struct Mark { pub tool: u8, pub color: [u8; 3], pub pts: Vec<(f32, f32)>, pub page: u16, pub fill: bool, pub text: String, pub live: bool }

/// слово, найденное OCR: рамка в долях кадра, sens - похоже на личные данные
#[derive(Clone, Debug)]
pub struct Wd { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub sens: bool }

#[derive(Clone, Copy, Debug)]
pub enum Drag { None, Start, End, Scrub, Corner(f32, f32), Shift(f32, f32, [f32; 4]), Vol, Draw, Words(usize), Pan(f32, f32, f32, f32), Edge(u8) }

/// снимок правок для отмены и возврата
#[derive(Clone)]
pub struct Snap { start: f64, end: f64, crop: [f32; 4], ratio: usize, db: f32, marks: Vec<Mark>, rot: u8 }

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
    /// «Рисовать»: заливка фигур, набираемая надпись (номер метки), слова OCR для «Скрыть»
    /// (ocr: 0 не запрашивалось, 1 идёт, 2 готово, 3 не вышло), выбранные слова, поворот кадра четвертями по часовой
    pub spin: Option<(bool, std::time::Instant)>, pub atrack: Option<usize>, pub atracks: usize, pub big: Option<(f32, f32)>, pub fill: bool, pub fstyle: Option<usize>, pub dims: (u32, u32), pub zoom: f32, pub pan: (f32, f32), pub editing: Option<usize>, pub words: Vec<Wd>, pub ocr: u8, pub want_ocr: bool, pub wsel: Option<(usize, usize)>, pub rot: u8,
    /// открыто меню сохранения («клювик»)
    pub menu: bool,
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
            video: kind == 1, hist: Vec::new(), undone: Vec::new(), peaks_abs: Vec::new(), want: None, busy: false,
            spin: None, atrack: None, atracks: 0, big: None, fill: false, fstyle: None, dims: (0, 0), zoom: 1.0, pan: (0.5, 0.5), editing: None, words: Vec::new(), ocr: 0, want_ocr: false, wsel: None, rot: 0, menu: false }
    }

    pub fn width(&self) -> f32 { self.big.map_or(W, |b| b.0) }
    pub fn height(&self) -> f32 { self.big.map_or_else(|| self.base_height(), |b| b.1) }
    /// можно ли растягивать окно (у «Громкости» раскладка фиксированная)
    pub fn can_resize(&self) -> bool { self.mode != Mode::Volume }
    /// размер окна без растягивания
    pub fn base_height(&self) -> f32 {
        match (self.mode, self.audio) {
            (Mode::Crop, _) => if self.video { 592.0 } else { 544.0 },
            (Mode::Mark, _) => 592.0,
            (Mode::Sign, _) => self.tall,
            (Mode::Volume, _) => 320.0,
            (_, true) => 292.0,
            _ => 490.0,
        }
    }
    fn btn_y(&self) -> f32 { self.height() - 56.0 }
    fn preview(&self) -> R {
        let h = self.height();
        (20.0, 52.0, self.width() - 40.0, match self.mode { Mode::Crop => if self.video { h - 212.0 } else { h - 204.0 }, Mode::Mark => h - 216.0, Mode::Sign => h - 172.0, _ => if self.big.is_some() { h - 220.0 } else { 270.0 } })
    }
    fn strip(&self) -> R { if self.audio { (20.0, 60.0, self.width() - 40.0, self.height() - 152.0) } else { (20.0, self.btn_y() - 96.0, self.width() - 40.0, 64.0) } }
    /// дорожка времени: у «Кадра» это тонкая полоса под просмотром
    fn track(&self) -> R { if self.mode == Mode::Crop { (92.0, self.btn_y() - 50.0, self.width() - 112.0, 34.0) } else { self.strip() } }
    fn close(&self) -> R { (self.width() - 44.0, 8.0, 28.0, 28.0) }
    fn max_btn(&self) -> R { (self.width() - 84.0, 8.0, 28.0, 28.0) }
    fn min_btn(&self) -> R { (self.width() - 124.0, 8.0, 28.0, 28.0) }
    /// шапка, за которую окно можно тащить: кроме кнопок «назад», «вперёд» и крестика
    pub fn caption(&self, x: f32, y: f32) -> bool { y < 44.0 && x < self.width() - if self.can_resize() { 130.0 } else { 50.0 } && (self.mode == Mode::Play || x > 92.0) }
    fn undo_btn(&self) -> R { (20.0, 8.0, 28.0, 28.0) }
    fn redo_btn(&self) -> R { (56.0, 8.0, 28.0, 28.0) }
    fn save(&self) -> R { (self.width() - 200.0, self.btn_y(), 146.0, 36.0) }
    fn arrow(&self) -> R { (self.width() - 53.0, self.btn_y(), 33.0, 36.0) }
    fn cancel(&self) -> R { (self.width() - 310.0, self.btn_y(), 100.0, 36.0) }
    /// куда можно сохранить: буфер обмена только для картинок
    fn targets(&self) -> &'static [Save] { if crate::media::kind(std::slice::from_ref(&self.file)) == 0 { &[Save::Copy, Save::Replace, Save::Clip] } else { &[Save::Copy, Save::Replace] } }
    fn menu_box(&self) -> R { let h = 12.0 + 40.0 * self.targets().len() as f32; (self.width() - 260.0, self.btn_y() - 8.0 - h, 240.0, h) }
    fn menu_item(&self, i: usize) -> R { let b = self.menu_box(); (b.0 + 6.0, b.1 + 6.0 + i as f32 * 40.0, b.2 - 12.0, 40.0) }
    fn play_btn(&self) -> R { if self.mode == Mode::Crop { (20.0, self.btn_y() - 50.0, 56.0, 34.0) } else { (20.0, self.btn_y(), 56.0, 36.0) } }
    fn chip(&self, i: usize) -> R { (20.0 + i as f32 * 84.0, if matches!(self.mode, Mode::Mark | Mode::Sign) { self.btn_y() - 50.0 } else { self.btn_y() }, 78.0, 36.0) }
    /// подпись PDF: «‹», «›», затем выбор пера: 0 и 1 листание, 2 свободное рисование, 3 прямая линия
    fn sign_chip(&self, i: usize) -> R {
        let y = self.btn_y() - 50.0;
        match i { 0 => (20.0, y, 40.0, 36.0), 1 => (66.0, y, 40.0, 36.0), 2 => (196.0, y, 86.0, 36.0), _ => (286.0, y, 86.0, 36.0) }
    }
    /// «Рисовать»: семь инструментов и «Заливка»
    fn mark_chip(&self, i: usize) -> R {
        const WS: [f32; 8] = [66.0, 82.0, 122.0, 62.0, 76.0, 66.0, 76.0, 104.0];
        (20.0 + WS[..i].iter().sum::<f32>() + 6.0 * i as f32, self.btn_y() - 50.0, WS[i], 36.0)
    }
    /// ряд над размером: поворот и рамка (у «Рисовать» - над рядом инструментов)
    /// выбор звуковой дорожки (если их больше одной): одна плашка со значком звука и кнопками «Все», 1..5, «…»
    fn track_box(&self) -> R {
        let (x0, y, h) = if self.mode == Mode::Crop { (96.0, self.row_y(), 28.0) } else if self.mode == Mode::Play { (236.0, self.btn_y(), 36.0) } else { (92.0, self.btn_y(), 36.0) };
        (x0, y, 40.0 + 50.0 + (self.track_buttons().saturating_sub(1)) as f32 * 34.0 + 8.0, h)
    }
    fn track_btn(&self, k: usize) -> R {
        let b = self.track_box();
        let x = b.0 + 40.0 + if k == 0 { 0.0 } else { 50.0 + (k - 1) as f32 * 34.0 };
        (x, b.1 + 3.0, if k == 0 { 46.0 } else { 30.0 }, b.3 - 6.0)
    }
    /// сколько кнопок: «Все», по одной на дорожку (до пяти) и «…», если дорожек больше пяти
    fn track_buttons(&self) -> usize { 1 + self.atracks.min(5) + usize::from(self.atracks > 5) }
    fn has_track_chip(&self) -> bool { self.atracks > 1 && !self.audio && matches!(self.mode, Mode::Trim | Mode::Play | Mode::Crop) }
    /// дорожка для предпросмотра звука (None - все сразу)
    pub fn play_track(&self) -> Option<usize> { if self.atracks > 1 { self.atrack.map(|n| n.min(self.atracks - 1)) } else { None } }
    /// что сохранять: одна дорожка или все (None)
    pub fn keep_track(&self) -> Option<usize> { if self.atracks > 1 { self.atrack } else { None } }
    fn pick_track(&mut self, k: usize) {
        self.atrack = match k {
            0 => None,
            6 => Some(match self.atrack { Some(n) if n >= 5 && n + 1 < self.atracks => n + 1, _ => 5 }),
            n => Some(n - 1),
        };
        if self.playing { self.restart_audio = true; }
    }
    fn row_y(&self) -> f32 { self.btn_y() - if self.mode == Mode::Crop && !self.video { 58.0 } else { 92.0 } }
    fn turn_btn(&self, cw: bool) -> R { (20.0 + if cw { 34.0 } else { 0.0 }, self.row_y(), 28.0, 28.0) }
    /// рамка-подложка есть у фото в «Кадре» и «Рисовать»
    fn has_frame_row(&self) -> bool { self.mode == Mode::Mark || (self.mode == Mode::Crop && !self.video) }
    /// кружок рамки: 0 - без рамки, 1..=6 - стили
    fn fswatch(&self, i: usize) -> (f32, f32) { (if self.mode == Mode::Mark { 100.0 } else { 188.0 } + i as f32 * 32.0, self.row_y() + 14.0) }
    /// вписанный кадр уменьшается, чтобы вокруг лежала рамка
    fn fk(&self) -> f32 { if self.fstyle.is_some() && self.has_frame_row() { 1.0 / 1.14 } else { 1.0 } }
    fn dot(&self, i: usize) -> (f32, f32) {
        if self.mode == Mode::Mark { (36.0 + i as f32 * 36.0, self.btn_y() + 18.0) } else { (390.0 + i as f32 * 36.0, self.btn_y() - 32.0) }
    }
    fn slider(&self) -> R { (TRACK.0 - 14.0, 96.0, TRACK.1 + 28.0, 50.0) }

    fn snap(&self) -> Snap { Snap { start: self.start, end: self.end, crop: self.crop, ratio: self.ratio, db: self.db, marks: self.marks.clone(), rot: self.rot } }
    fn push_hist(&mut self) {
        self.hist.push(self.snap());
        if self.hist.len() > 200 { self.hist.remove(0); }
        self.undone.clear();
    }
    fn restore(&mut self, s: Snap) {
        (self.start, self.end, self.crop, self.ratio, self.db, self.marks) = (s.start, s.end, s.crop, s.ratio, s.db, s.marks);
        self.cur = None;
        self.editing = None;
        self.wsel = None;
        for _ in 0..(s.rot + 4 - self.rot) % 4 { self.frame = self.frame.as_ref().map(rot_cw); }
        self.rot = s.rot;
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
        let (fw, fh) = (f.width() as f32, f.height() as f32);
        // с рамкой по краям остаётся поле в 7% большей стороны: оно тоже должно поместиться в просмотр
        let room = if self.fk() < 1.0 { 0.14 * fw.max(fh) } else { 0.0 };
        let s = (p.2 / (fw + room)).min(p.3 / (fh + room)) * self.zoom;
        let (w, h) = (f.width() as f32 * s, f.height() as f32 * s);
        // pan - какая точка кадра (доли) лежит в середине просмотра
        (p.0 + p.2 / 2.0 - self.pan.0 * w, p.1 + p.3 / 2.0 - self.pan.1 * h, w, h)
    }

    /// видимая часть кадра: сюда рисуют и нажимают (при увеличении кадр шире просмотра)
    fn canvas(&self) -> R {
        let (p, f) = (self.preview(), self.frame_rect());
        let (l, t) = (p.0.max(f.0), p.1.max(f.1));
        (l, t, ((p.0 + p.2).min(f.0 + f.2) - l).max(0.0), ((p.1 + p.3).min(f.1 + f.3) - t).max(0.0))
    }

    /// масштаб «Рисовать» и «Подписи»: точка под курсором остаётся на месте
    fn zoom_at(&mut self, x: f32, y: f32, k: f32) {
        if !matches!(self.mode, Mode::Mark | Mode::Sign | Mode::Crop) || self.frame.is_none() { return; }
        let f = self.frame_rect();
        let (u, v) = ((x - f.0) / f.2, (y - f.1) / f.3);
        self.zoom = (self.zoom * k).clamp(1.0, 10.0);
        if self.zoom < 1.01 { self.zoom = 1.0; self.pan = (0.5, 0.5); return; }
        let (p, g) = (self.preview(), self.frame_rect());
        self.pan = (((p.0 + p.2 / 2.0 - x) / g.2 + u).clamp(0.0, 1.0), ((p.1 + p.3 / 2.0 - y) / g.3 + v).clamp(0.0, 1.0));
    }
    /// колесо: с Ctrl - масштаб, без него при увеличении - прокрутка (Shift - вбок)
    pub fn wheel(&mut self, x: f32, y: f32, delta: i32, ctrl: bool, shift: bool) -> bool {
        if !matches!(self.mode, Mode::Mark | Mode::Sign | Mode::Crop) { return false; }
        if ctrl { self.zoom_at(x, y, if delta > 0 { 1.2 } else { 1.0 / 1.2 }); return true; }
        if self.zoom <= 1.0 { return false; }
        let g = self.frame_rect();
        let step = delta as f32 / 120.0 * 70.0;
        if shift { self.pan.0 = (self.pan.0 - step / g.2).clamp(0.0, 1.0); } else { self.pan.1 = (self.pan.1 - step / g.3).clamp(0.0, 1.0); }
        true
    }
    /// перетаскивание кадра средней кнопкой мыши
    pub fn pan_start(&mut self, x: f32, y: f32) { if self.zoom > 1.0 && matches!(self.mode, Mode::Mark | Mode::Sign | Mode::Crop) { self.drag = Drag::Pan(x, y, self.pan.0, self.pan.1); } }

    pub fn set_frame(&mut self, map: Pixmap) {
        let first = self.frame.is_none();
        // кадры видео приходят в исходном положении: поворот «Кадра» применяется к каждому
        let map = (0..self.rot).fold(map, |m, _| rot_cw(&m));
        self.frame = Some(map);
        if first && self.mode == Mode::Crop { self.crop = [0.0, 0.0, 1.0, 1.0]; }
    }

    /// поворот кадра на четверть оборота; рамка поворачивается вместе с картинкой
    fn turn(&mut self, cw: bool) {
        if self.frame.is_none() { return; }
        self.push_hist();
        self.frame = self.frame.as_ref().map(|m| if cw { rot_cw(m) } else { rot_cw(&rot_cw(&rot_cw(m))) });
        self.rot = (self.rot + if cw { 1 } else { 3 }) % 4;
        let [x, y, w, h] = self.crop;
        self.crop = if cw { [1.0 - y - h, x, h, w] } else { [y, 1.0 - x - w, h, w] };
        // пропорция переворачивается: 16:9 становится 9:16; у 4:3 пары нет, рамка остаётся свободной
        self.ratio = match self.ratio { 2 => 3, 3 => 2, 1 => 1, _ => 0 };
        self.spin = Some((cw, std::time::Instant::now()));
    }

    /// сколько поворот длится на экране
    const SPIN: f32 = 0.24;
    /// ход плавного поворота 0..1 (None, когда он не идёт)
    fn spinning(&self) -> Option<(bool, f32)> {
        let (cw, t0) = self.spin?;
        let t = t0.elapsed().as_secs_f32() / Self::SPIN;
        (t < 1.0).then_some((cw, t))
    }
    /// нужно ли перерисовывать окно ради анимации (по таймеру в win.rs)
    pub fn animating(&mut self) -> bool {
        // после конца поворота нужен ещё один кадр: на нём возвращается сетка обрезки
        self.spinning().is_some() || self.spin.take().is_some()
    }

    fn edit_mark(&mut self) -> Option<&mut Mark> { self.editing.and_then(|i| self.marks.get_mut(i)) }
    /// символ с клавиатуры в набираемую надпись
    pub fn typed(&mut self, c: char) -> bool {
        match self.edit_mark() { Some(m) if !c.is_control() && m.text.chars().count() < 200 => { m.text.push(c); true } _ => false }
    }
    /// конец набора: пустая надпись пропадает вместе со шагом отмены
    fn end_text(&mut self) {
        if let Some(i) = self.editing.take() {
            if self.marks.get(i).is_some_and(|m| m.text.trim().is_empty()) { self.marks.remove(i); self.hist.pop(); }
            else if let Some(m) = self.marks.get_mut(i) { m.live = false; }
        }
    }

    /// слово OCR под точкой (доли кадра)
    fn word_at(&self, p: (f32, f32)) -> Option<usize> {
        self.words.iter().position(|w| { let pad = w.h * 0.15; p.0 >= w.x - pad && p.0 <= w.x + w.w + pad && p.1 >= w.y - pad && p.1 <= w.y + w.h + pad })
    }
    /// слова OCR и пометки личных данных
    pub fn set_words(&mut self, lines: Vec<Vec<crate::privacy::Word>>, iw: f32, ih: f32) {
        let flags = crate::privacy::flags(&lines);
        self.words.clear();
        for (line, f) in lines.iter().zip(flags) {
            for (w, sens) in line.iter().zip(f) { self.words.push(Wd { x: w.x / iw, y: w.y / ih, w: w.w / iw, h: w.h / ih, sens }); }
        }
        self.ocr = if self.words.is_empty() { 3 } else { 2 };
    }
    /// слова a..=b закрываются мозаикой, по одной рамке на строку; одиночный щелчок по закрытому слову открывает его
    fn hide_words(&mut self, a: usize, b: usize) {
        let center = |w: &Wd| (w.x + w.w / 2.0, w.y + w.h / 2.0);
        let covers = |m: &Mark, c: (f32, f32)| m.tool == 8 && m.pts.len() >= 2 && {
            let (p, q) = (m.pts[0], m.pts[m.pts.len() - 1]);
            c.0 >= p.0.min(q.0) && c.0 <= p.0.max(q.0) && c.1 >= p.1.min(q.1) && c.1 <= p.1.max(q.1)
        };
        if a == b {
            let c = center(&self.words[a]);
            if self.marks.iter().any(|m| covers(m, c)) {
                self.push_hist();
                self.marks.retain(|m| !covers(m, c));
                return;
            }
        }
        let mut rects: Vec<[f32; 4]> = Vec::new();
        let mut last: Option<&Wd> = None;
        for w in &self.words[a..=b] {
            let pad = w.h * 0.2;
            let r = [w.x - pad, w.y - pad, w.x + w.w + pad, w.y + w.h + pad];
            match (rects.last_mut(), last) {
                (Some(cur), Some(prev)) if (w.y - prev.y).abs() < prev.h * 0.6 => { cur[0] = cur[0].min(r[0]); cur[1] = cur[1].min(r[1]); cur[2] = cur[2].max(r[2]); cur[3] = cur[3].max(r[3]); }
                _ => rects.push(r),
            }
            last = Some(w);
        }
        self.push_hist();
        for r in rects { self.marks.push(Mark { tool: 8, pts: vec![(r[0].max(0.0), r[1].max(0.0)), (r[2].min(1.0), r[3].min(1.0))], ..Default::default() }); }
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

    /// сторона рамки под точкой: 0 левая, 1 верхняя, 2 правая, 3 нижняя
    fn edge_at(&self, x: f32, y: f32) -> Option<u8> {
        let (l, t, w, h) = self.crop_px();
        let (r, b, tol) = (l + w, t + h, 9.0);
        let within_x = x >= l - tol && x <= r + tol;
        let within_y = y >= t - tol && y <= b + tol;
        [((x - l).abs(), within_y, 0u8), ((y - t).abs(), within_x, 1), ((x - r).abs(), within_y, 2), ((y - b).abs(), within_x, 3)]
            .into_iter().filter(|(d, ok, _)| *ok && *d <= tol).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, _, side)| side)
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
        // щелчок вне места набора заканчивает надпись
        if self.editing.is_some() && !(self.mode == Mode::Mark && self.tool == 7 && inside(self.canvas(), x, y)) { self.end_text(); }
        // открытое меню забирает щелчок целиком
        if self.menu {
            self.menu = false;
            let picked = self.targets().iter().copied().enumerate().find(|&(i, _)| inside(self.menu_item(i), x, y));
            return picked.filter(|_| self.can_save()).map(|(_, to)| Cmd::Save(to));
        }
        if inside(self.close(), x, y) { return Some(Cmd::Close); }
        if self.can_resize() {
            if inside(self.max_btn(), x, y) { return Some(Cmd::Maximize); }
            if inside(self.min_btn(), x, y) { return Some(Cmd::Minimize); }
        }
        if self.has_track_chip() {
            if let Some(k) = (0..self.track_buttons()).find(|&k| inside(self.track_btn(k), x, y)) { self.pick_track(k); return None; }
        }
        if self.mode != Mode::Play {
            if inside(self.cancel(), x, y) { return Some(Cmd::Close); }
            if inside(self.save(), x, y) { return self.can_save().then_some(Cmd::Save(default_save())); }
            if inside(self.arrow(), x, y) { self.menu = self.can_save(); return None; }
            if inside(self.undo_btn(), x, y) { self.undo(); return None; }
            if inside(self.redo_btn(), x, y) { self.redo(); return None; }
            if self.mode == Mode::Crop {
                for cw in [false, true] { if inside(self.turn_btn(cw), x, y) { self.turn(cw); return None; } }
            }

            if self.has_frame_row() && self.frame.is_some() {
                for i in 0..=6 {
                    let (cx, cy) = self.fswatch(i);
                    if (x - cx).hypot(y - cy) <= 15.0 { self.fstyle = if i == 0 || self.fstyle == Some(i - 1) { None } else { Some(i - 1) }; return None; }
                }
            }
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
                // увеличенный кадр шире просмотра: рамкой управляют только внутри просмотра
                let pv = self.preview();
                if self.frame.is_some() && (self.zoom <= 1.0 || inside((pv.0 - 14.0, pv.1 - 14.0, pv.2 + 28.0, pv.3 + 28.0), x, y)) {
                    let (l, t, w, h) = self.crop_px();
                    let (r, b) = (l + w, t + h);
                    let c = self.crop;
                    // углы: противоположный угол остаётся на месте
                    let corners = [((l, t), (c[0] + c[2], c[1] + c[3])), ((r, t), (c[0], c[1] + c[3])), ((r, b), (c[0], c[1])), ((l, b), (c[0] + c[2], c[1]))];
                    self.drag = match corners.iter().find(|((cx, cy), _)| (x - cx).hypot(y - cy) <= 16.0) {
                        Some((_, anchor)) => Drag::Corner(anchor.0, anchor.1),
                        // сторона: двигается она одна, пропорция становится свободной
                        None => match self.edge_at(x, y) {
                            Some(side) => { self.ratio = 0; Drag::Edge(side) }
                            None if inside((l, t, w, h), x, y) => Drag::Shift(x, y, c),
                            // вне рамки увеличенный кадр можно двигать левой кнопкой
                            None if self.zoom > 1.0 => Drag::Pan(x, y, self.pan.0, self.pan.1),
                            None => Drag::None,
                        },
                    };
                    if !matches!(self.drag, Drag::None | Drag::Pan(..)) { self.push_hist(); }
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
                if self.frame.is_some() && inside(self.canvas(), x, y) {
                    self.cur = Some(Mark { tool: self.tool as u8, color: MARK_COLORS[self.color], pts: vec![self.norm(x, y)], page: self.page as u16, ..Default::default() });
                    self.drag = Drag::Draw;
                }
            }
            Mode::Mark => {
                for (i, (id, _)) in MARK_TOOLS.iter().enumerate() {
                    if inside(self.mark_chip(i), x, y) {
                        self.tool = *id as usize;
                        // «Скрыть»: слова ищутся один раз при первом выборе
                        if *id == 8 && self.ocr == 0 { self.ocr = 1; self.want_ocr = true; }
                        return None;
                    }
                }
                if matches!(self.tool, 2 | 6) && inside(self.mark_chip(7), x, y) { self.fill = !self.fill; return None; }
                for i in 0..MARK_COLORS.len() { let (cx, cy) = self.dot(i); if (x - cx).hypot(y - cy) <= 15.0 { self.color = i; return None; } }
                if self.frame.is_some() && inside(self.canvas(), x, y) {
                    let p = self.norm(x, y);
                    let color = MARK_COLORS[self.color];
                    match self.tool {
                        7 => {
                            self.end_text();
                            self.push_hist();
                            self.marks.push(Mark { tool: 7, color, pts: vec![p], live: true, ..Default::default() });
                            self.editing = Some(self.marks.len() - 1);
                        }
                        8 => match self.word_at(p) {
                            Some(i) => { self.drag = Drag::Words(i); self.wsel = Some((i, i)); }
                            None => { self.cur = Some(Mark { tool: 8, pts: vec![p], ..Default::default() }); self.drag = Drag::Draw; }
                        },
                        t => {
                            self.cur = Some(Mark { tool: t as u8, color, pts: vec![p], fill: self.fill && matches!(t, 2 | 6), ..Default::default() });
                            self.drag = Drag::Draw;
                        }
                    }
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
            Drag::Edge(side) => {
                let m = self.norm(x, y);
                let c = self.crop;
                let (mut l, mut t, mut r, mut b) = (c[0], c[1], c[0] + c[2], c[1] + c[3]);
                match side { 0 => l = m.0.min(r - 0.02), 1 => t = m.1.min(b - 0.02), 2 => r = m.0.max(l + 0.02), _ => b = m.1.max(t + 0.02) }
                self.crop = [l, t, r - l, b - t];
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
            Drag::Pan(x0, y0, px, py) => {
                let g = self.frame_rect();
                self.pan = ((px - (x - x0) / g.2).clamp(0.0, 1.0), (py - (y - y0) / g.3).clamp(0.0, 1.0));
                true
            }
            Drag::Words(from) => {
                if let Some(j) = self.word_at(self.norm(x, y)) { self.wsel = Some((from.min(j), from.max(j))); }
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
        if let (Drag::Words(_), Some((a, b))) = (self.drag, self.wsel.take()) { self.hide_words(a, b); }
        if let (Drag::Draw, Some(mut m)) = (self.drag, self.cur.take()) {
            // одиночный клик пером оставляет точку, стрелка и рамка без движения не создаются
            if m.pts.len() == 1 && matches!(m.tool, 0 | 4) { let p = m.pts[0]; m.pts.push(p); }
            if m.pts.len() >= 2 { self.push_hist(); self.marks.push(m); }
        }
        self.drag = Drag::None;
    }

    pub fn key(&mut self, vk: u16, shift: bool, ctrl: bool) -> Option<Cmd> {
        // Ctrl и плюс, минус, 0: масштаб «Рисовать» и «Подписи»
        if ctrl && !shift || ctrl && vk == 0xBB {
            let p = self.preview();
            let (cx, cy) = (p.0 + p.2 / 2.0, p.1 + p.3 / 2.0);
            match vk {
                0xBB | 0x6B => { self.zoom_at(cx, cy, 1.25); return None; }
                0xBD | 0x6D => { self.zoom_at(cx, cy, 0.8); return None; }
                0x30 | 0x60 => { self.zoom = 1.0; self.pan = (0.5, 0.5); return None; }
                _ => {}
            }
        }
        // пока набирается надпись: Enter и Esc заканчивают набор, Backspace стирает
        if self.editing.is_some() && !ctrl {
            match vk {
                0x0D | 0x1B => { self.end_text(); return None; }
                0x08 => { if let Some(m) = self.edit_mark() { m.text.pop(); } return None; }
                _ => {}
            }
        }
        match vk {
            // Esc: сначала закрывает меню, потом выходит из полного экрана, и только затем закрывает окно
            0x1B if self.menu => { self.menu = false; None }
            0x1B if self.big.is_some() => Some(Cmd::Maximize),
            0x1B => Some(Cmd::Close),
            0x0D => self.can_save().then_some(Cmd::Save(default_save())),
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
        let (w, h) = (self.width() as u32, self.height() as u32);
        let mut map = Pixmap::new(w, h).expect("pixmap");
        let (base, ink) = colors(palette);
        let soft = |a: u8| [ink[0], ink[1], ink[2], a];
        let dark = [24, 14, 4, 255];
        fill(&mut map, rrect(0.0, 0.0, w as f32, h as f32, if self.big.is_some() { 0.0 } else { 14.0 }), paint(base.0, base.1, base.2, body.max(200).saturating_add(10)));
        stroke(&mut map, rrect(0.5, 0.5, w as f32 - 1.0, h as f32 - 1.0, if self.big.is_some() { 0.0 } else { 14.0 }), paint(ink[0], ink[1], ink[2], 46), 1.2);
        let name = self.file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let label = match self.mode { Mode::Trim => "Обрезать", Mode::Crop => "Кадр", Mode::Volume => "Громкость", Mode::Mark => "Рисовать", Mode::Play => "Плеер", Mode::Sign => "Подпись" };
        text_at(&mut map, font, &format!("{} · {}", t(label), name), if self.mode == Mode::Play { 20.0 } else { 104.0 }, 22.0, 15.0, ink, 560.0, false);
        let c = self.close();
        let mut cross = PathBuilder::new();
        cross.move_to(c.0 + 8.0, c.1 + 8.0); cross.line_to(c.0 + 20.0, c.1 + 20.0);
        cross.move_to(c.0 + 20.0, c.1 + 8.0); cross.line_to(c.0 + 8.0, c.1 + 20.0);
        if let Some(p) = cross.finish() { map.stroke_path(&p, &paint(ink[0], ink[1], ink[2], 190), &Stroke { width: 2.0, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None); }
        if self.can_resize() {
            // свернуть (чёрточка) и развернуть (квадрат; в развёрнутом окне - два сдвинутых квадрата)
            let (m, x) = (self.min_btn(), self.max_btn());
            let line = paint(ink[0], ink[1], ink[2], 190);
            let mut b = PathBuilder::new();
            b.move_to(m.0 + 8.0, m.1 + 19.0); b.line_to(m.0 + 20.0, m.1 + 19.0);
            if let Some(p) = b.finish() { map.stroke_path(&p, &line, &Stroke { width: 2.0, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None); }
            let squares: &[(f32, f32)] = if self.big.is_some() { &[(10.5, 7.5), (8.0, 10.0)] } else { &[(8.0, 8.0)] };
            for &(dx, dy) in squares {
                let side = if self.big.is_some() { 9.5 } else { 12.0 };
                if let Some(p) = rrect(x.0 + dx, x.1 + dy, side, side, 2.0) { map.stroke_path(&p, &line, &Stroke { width: 1.8, ..Stroke::default() }, Transform::identity(), None); }
            }
        }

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
            // сохранение и клювик - одна кнопка с тонкой чертой между ними
            let (r, a) = (self.save(), self.arrow());
            button(&mut map, (r.0, r.1, r.2 + a.2, r.3), "", false, true);
            text(&mut map, font, &t(if default_save() == Save::Replace { "Сохранить" } else { "Сохранить копию" }), r.0 + r.2 / 2.0, r.1 + r.3 / 2.0, 14.0, [24, 14, 4, 255], r.2 - 12.0);
            if let Some(line) = Rect::from_xywh(a.0, a.1 + 8.0, 1.0, a.3 - 16.0) { map.fill_rect(line, &paint(24, 14, 4, 110), Transform::identity(), None); }
            let a = self.arrow();
            let (ax, ay) = (a.0 + a.2 / 2.0, a.1 + a.3 / 2.0);
            let mut v = PathBuilder::new();
            v.move_to(ax - 5.0, ay + 2.5); v.line_to(ax, ay - 2.5); v.line_to(ax + 5.0, ay + 2.5);
            if let Some(p) = v.finish() { map.stroke_path(&p, &paint(24, 14, 4, 255), &Stroke { width: 2.0, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() }, Transform::identity(), None); }
            button(&mut map, self.cancel(), &t("Отмена"), false, false);
            curved(&mut map, self.undo_btn(), false, !self.hist.is_empty(), ink);
            curved(&mut map, self.redo_btn(), true, !self.undone.is_empty(), ink);
        }
        if self.has_track_chip() {
            // плашка: значок звука и переключатель; выбранная кнопка залита цветом, остальные без фона
            let bx = self.track_box();
            fill(&mut map, rrect(bx.0, bx.1, bx.2, bx.3, bx.3 / 2.0), paint(ink[0], ink[1], ink[2], 16));
            crate::icons::draw(&mut map, "spk", bx.0 + 20.0, bx.1 + bx.3 / 2.0, 0.85, soft(190));
            for k in 0..self.track_buttons() {
                let label = match k { 0 => t("Все").to_string(), 6 => self.atrack.filter(|&n| n >= 5).map_or("…".to_string(), |n| (n + 1).to_string()), n => n.to_string() };
                let on = match self.atrack { None => k == 0, Some(n) => if n < 5 { k == n + 1 } else { k == 6 } };
                let r = self.track_btn(k);
                if on { fill(&mut map, rrect(r.0, r.1, r.2, r.3, r.3 / 2.0), paint(accent.0, accent.1, accent.2, 255)); }
                crate::draw::text(&mut map, font, &label, r.0 + r.2 / 2.0, r.1 + r.3 / 2.0, 13.0, if on { [24, 14, 4, 255] } else { ink }, r.2 - 4.0);
            }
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
                    text_at(&mut map, font, &format!("{} / {}", clock(self.pos), clock(self.dur)), 92.0, self.btn_y() + 18.0, 14.0, ink, 136.0, false);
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
                if self.frame.is_none() { loading(&mut map, p); }
                else if let Some(mut layer) = Pixmap::new(map.width(), map.height()) {
                    // кадр, рамка и подложка рисуются на слое: при увеличении всё лишнее обрезается по краям просмотра
                    if let (Some((cw, t)), Some(img)) = (self.spinning(), self.frame.as_ref()) {
                        // плавный поворот: новый кадр показан в прежнем положении и доворачивается; размер плавно переходит к новому
                        let ease = 1.0 - (1.0 - t).powi(3);
                        let (fw, fh) = (img.width() as f32, img.height() as f32);
                        let fit = |w: f32, h: f32| (p.2 / w).min(p.3 / h);
                        let scale = fit(fh, fw) + (fit(fw, fh) - fit(fh, fw)) * ease;
                        let angle = (if cw { -90.0 } else { 90.0 }) * (1.0 - ease);
                        let ts = Transform::from_translate(p.0 + p.2 / 2.0, p.1 + p.3 / 2.0).pre_rotate(angle).pre_scale(scale, scale).pre_translate(-fw / 2.0, -fh / 2.0);
                        layer.draw_pixmap(0, 0, img.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() }, ts, None);
                    } else {
                        self.draw_backdrop(&mut layer, self.frame_rect());
                        self.draw_frame(&mut layer, p);
                        self.draw_crop(&mut layer, accent);
                    }
                    let mask = clip(&map, rrect(p.0, p.1, p.2, p.3, 10.0));
                    map.draw_pixmap(0, 0, layer.as_ref(), &PixmapPaint::default(), Transform::identity(), mask.as_ref());
                    if self.zoom > 1.0 { text_at(&mut map, font, &format!("{:.0}%", self.zoom * 100.0), p.0 + p.2 - 60.0, p.1 + p.3 - 14.0, 12.0, [255, 255, 255, 220], 54.0, false); }
                }
                if self.frame.is_some() {
                    let size = self.size_label();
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
                    for (w, a, c) in [(3.0, 90u8, 0u8), (1.5, 255, 255)] { if let Some(r) = Rect::from_xywh(x - w / 2.0, t.1 + 2.0, w, t.3 - 4.0) { fillr(&mut map, r, &paint(c, c, c, a), None); } }
                }
                for (i, (label, _)) in RATIOS.iter().enumerate() { button(&mut map, self.chip(i), &t(label), self.ratio == i, false); }
                for cw in [false, true] { turn_icon(&mut map, self.turn_btn(cw), cw, self.frame.is_some(), ink); }
                self.draw_fswatches(&mut map, font, ink, accent);
            }
            Mode::Volume => {
                let sign = if self.db > 0.0 { "+" } else { "" };
                text(&mut map, font, &format!("{sign}{:.1} {}", self.db, t("дБ")), self.width() / 2.0, 66.0, 30.0, ink, 400.0);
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
                if self.frame.is_none() { loading(&mut map, p); }
                else if let Some(mut layer) = Pixmap::new(p.2 as u32, p.3 as u32) {
                    // просмотр рисуется на своём слое: при увеличении всё лишнее обрезается по краям просмотра
                    let fr = self.frame_rect();
                    let local = (fr.0 - p.0, fr.1 - p.1, fr.2, fr.3);
                    self.draw_backdrop(&mut layer, local);
                    if let Some(img) = &self.frame {
                        let mask = if self.fstyle.is_some() { clip(&layer, rrect(local.0, local.1, local.2, local.3, (local.2.min(local.3) * 0.035).clamp(4.0, 40.0))) } else { None };
                        let s = local.2 / img.width() as f32;
                        layer.draw_pixmap(0, 0, img.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() }, Transform::from_row(s, 0.0, 0.0, s, local.0, local.1), mask.as_ref());
                    }
                    let all: Vec<&Mark> = self.marks.iter().chain(self.cur.iter()).filter(|m| m.page as usize == self.page).collect();
                    draw_marks(&mut layer, &all, local, None, Some(font));
                    if self.mode == Mode::Mark && self.tool == 8 { self.draw_words(&mut layer, accent, local); }
                    let mask = clip(&map, rrect(p.0, p.1, p.2, p.3, 10.0));
                    map.draw_pixmap(p.0 as i32, p.1 as i32, layer.as_ref(), &PixmapPaint::default(), Transform::identity(), mask.as_ref());
                }
                if self.zoom > 1.0 { text_at(&mut map, font, &format!("{:.0}%", self.zoom * 100.0), p.0 + p.2 - 60.0, p.1 + 16.0, 12.0, [255, 255, 255, 220], 54.0, false); }
                if self.mode == Mode::Sign {
                    button(&mut map, self.sign_chip(0), "‹", false, false);
                    button(&mut map, self.sign_chip(1), "›", false, false);
                    text_at(&mut map, font, &format!("{} {}/{}", t("Стр."), self.page + 1, self.pages), 116.0, self.sign_chip(0).1 + 8.0, 14.0, ink, 76.0, false);
                    button(&mut map, self.sign_chip(2), &t("Рисовать"), self.tool == 4, false);
                    button(&mut map, self.sign_chip(3), &t("Линия"), self.tool == 5, false);
                    if !self.note.is_empty() { text_at(&mut map, font, &self.note, 20.0, p.1 + 8.0, 12.0, [232, 84, 76, 230], 600.0, false); }
                } else {
                    for (i, (id, label)) in MARK_TOOLS.iter().enumerate() { button(&mut map, self.mark_chip(i), &t(label), self.tool == *id as usize, false); }
                    if matches!(self.tool, 2 | 6) {
                        // заливка относится к выбранной фигуре: флажок, а не отдельный инструмент
                        let r = self.mark_chip(7);
                        fill(&mut map, rrect(r.0, r.1, r.2, r.3, 10.0), paint(ink[0], ink[1], ink[2], 14));
                        let (bx, by) = (r.0 + 12.0, r.1 + r.3 / 2.0 - 8.0);
                        if self.fill { fill(&mut map, rrect(bx, by, 16.0, 16.0, 4.0), paint(accent.0, accent.1, accent.2, 255)); }
                        else { stroke(&mut map, rrect(bx + 0.8, by + 0.8, 14.4, 14.4, 4.0), paint(ink[0], ink[1], ink[2], 150), 1.6); }
                        if self.fill {
                            let mut c = PathBuilder::new();
                            c.move_to(bx + 3.5, by + 8.5); c.line_to(bx + 7.0, by + 12.0); c.line_to(bx + 12.5, by + 4.5);
                            if let Some(p) = c.finish() { map.stroke_path(&p, &paint(24, 14, 4, 255), &Stroke { width: 2.0, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() }, Transform::identity(), None); }
                        }
                        text_at(&mut map, font, &t("Заливка"), r.0 + 36.0, r.1 + r.3 / 2.0, 14.0, ink, r.2 - 40.0, false);
                    }
                    self.draw_fswatches(&mut map, font, ink, accent);
                    let hint = match (self.tool, self.ocr) {
                        (7, _) => t("Клик и Enter").to_string(),
                        (8, 1) => format!("{}…", t("Поиск текста")),
                        (8, 3) => t("Текст не найден: рамкой").to_string(),
                        (8, _) => t("Слова: клик или протяжка").to_string(),
                        _ => String::new(),
                    };
                    if !hint.is_empty() { text_at(&mut map, font, &hint, 244.0, self.btn_y() + 18.0, 12.0, soft(150), 206.0, false); }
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
        if self.menu {
            let b = self.menu_box();
            fill(&mut map, rrect(b.0, b.1, b.2, b.3, 12.0), paint(base.0, base.1, base.2, 255));
            stroke(&mut map, rrect(b.0, b.1, b.2, b.3, 12.0), paint(ink[0], ink[1], ink[2], 60), 1.0);
            let default = if default_save() == Save::Copy { 0 } else { 1 };
            for (i, (label, hint)) in [("Сохранить копию", ""), ("Сохранить", "заменить исходный"), ("Копировать в буфер", "")].into_iter().take(self.targets().len()).enumerate() {
                let r = self.menu_item(i);
                // пункт, который выполняет основная кнопка, подсвечен
                if i == default { fill(&mut map, rrect(r.0, r.1 + 2.0, r.2, r.3 - 4.0, 8.0), paint(accent.0, accent.1, accent.2, 70)); }
                let cy = r.1 + r.3 / 2.0;
                text_at(&mut map, font, &t(label), r.0 + 12.0, if hint.is_empty() { cy } else { cy - 7.0 }, 14.0, ink, r.2 - 20.0, false);
                if !hint.is_empty() { text_at(&mut map, font, &t(hint), r.0 + 12.0, cy + 10.0, 11.0, soft(130), r.2 - 20.0, false); }
            }
        }
        // почти невидимые пиксели: окно ловит мышь на всей площади
        for px in map.pixels_mut() { if px.alpha() == 0 { *px = PremultipliedColorU8::from_rgba(0, 0, 0, 1).expect("alpha"); } }
        map
    }

    /// размер результата в пикселях («1920 × 1080»); пока размер файла неизвестен - в процентах
    fn size_label(&self) -> String {
        if self.dims.0 == 0 { return format!("{:.0}% × {:.0}%", self.crop[2] * 100.0, self.crop[3] * 100.0); }
        let (dw, dh) = if self.rot % 2 == 1 { (self.dims.1, self.dims.0) } else { self.dims };
        format!("{} × {}", (self.crop[2] * dw as f32).round().max(1.0), (self.crop[3] * dh as f32).round().max(1.0))
    }

    /// градиентная подложка под кадром (рамка, которая ляжет на результат)
    fn draw_backdrop(&self, map: &mut Pixmap, fr: R) {
        let Some(i) = self.fstyle.filter(|_| self.has_frame_row()) else { return };
        let (c1, c2) = crate::media::FRAMES[i.min(5)];
        let pad = fr.2.max(fr.3) * 0.07;
        let (x, y, w, h) = (fr.0 - pad, fr.1 - pad, fr.2 + 2.0 * pad, fr.3 + 2.0 * pad);
        let mut bg = Paint::default();
        bg.anti_alias = true;
        if let Some(sh) = LinearGradient::new(Point::from_xy(x, y), Point::from_xy(x + w, y + h),
            vec![GradientStop::new(0.0, Color::from_rgba8(c1[0], c1[1], c1[2], 255)), GradientStop::new(1.0, Color::from_rgba8(c2[0], c2[1], c2[2], 255))], SpreadMode::Pad, Transform::identity()) {
            bg.shader = sh;
            if let Some(path) = rrect(x, y, w, h, 10.0) { map.fill_path(&path, &bg, FillRule::Winding, Transform::identity(), None); }
        }
    }

    /// ряд выбора рамки: «без рамки» и шесть стилей
    fn draw_fswatches(&self, map: &mut Pixmap, font: &FontVec, ink: [u8; 4], accent: (u8, u8, u8)) {
        if !self.has_frame_row() || self.frame.is_none() { return; }
        let lx = if self.mode == Mode::Mark { 20.0 } else { 104.0 };
        text_at(map, font, &t("Рамка"), lx, self.row_y() + 14.0, 14.0, [ink[0], ink[1], ink[2], 200], 70.0, false);
        for i in 0..=6 {
            let (cx, cy) = self.fswatch(i);
            let Some(circle) = PathBuilder::from_circle(cx, cy, 11.0) else { continue };
            if i == 0 {
                map.fill_path(&circle, &paint(ink[0], ink[1], ink[2], 24), FillRule::Winding, Transform::identity(), None);
                let mut slash = PathBuilder::new();
                slash.move_to(cx - 6.0, cy + 6.0); slash.line_to(cx + 6.0, cy - 6.0);
                if let Some(p) = slash.finish() { map.stroke_path(&p, &paint(ink[0], ink[1], ink[2], 150), &Stroke { width: 1.6, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None); }
            } else {
                let (c1, c2) = crate::media::FRAMES[i - 1];
                let mut p = Paint::default();
                p.anti_alias = true;
                if let Some(sh) = LinearGradient::new(Point::from_xy(cx - 11.0, cy - 11.0), Point::from_xy(cx + 11.0, cy + 11.0),
                    vec![GradientStop::new(0.0, Color::from_rgba8(c1[0], c1[1], c1[2], 255)), GradientStop::new(1.0, Color::from_rgba8(c2[0], c2[1], c2[2], 255))], SpreadMode::Pad, Transform::identity()) { p.shader = sh; }
                map.fill_path(&circle, &p, FillRule::Winding, Transform::identity(), None);
            }
            let on = self.fstyle.map_or(0, |v| v + 1) == i;
            map.stroke_path(&circle, &if on { paint(accent.0, accent.1, accent.2, 255) } else { paint(ink[0], ink[1], ink[2], 70) }, &Stroke { width: if on { 3.0 } else { 1.2 }, ..Stroke::default() }, Transform::identity(), None);
        }
    }

    /// «Скрыть»: найденные слова; личные данные подсвечены, выбранные протяжкой закрашены
    fn draw_words(&self, map: &mut Pixmap, accent: (u8, u8, u8), f: R) {
        for (i, w) in self.words.iter().enumerate() {
            let r = (f.0 + w.x * f.2, f.1 + w.y * f.3, w.w * f.2, w.h * f.3);
            let picked = self.wsel.is_some_and(|(a, b)| i >= a && i <= b);
            if picked { fill(map, rrect(r.0, r.1, r.2, r.3, 3.0), paint(accent.0, accent.1, accent.2, 120)); }
            else if w.sens {
                fill(map, rrect(r.0, r.1, r.2, r.3, 3.0), paint(accent.0, accent.1, accent.2, 55));
                stroke(map, rrect(r.0, r.1, r.2, r.3, 3.0), paint(accent.0, accent.1, accent.2, 220), 1.8);
            } else { stroke(map, rrect(r.0, r.1, r.2, r.3, 3.0), paint(255, 255, 255, 70), 1.0); }
        }
    }

    fn draw_frame(&self, map: &mut Pixmap, p: R) {
        let Some(f) = &self.frame else { return };
        let fr = self.frame_rect();
        let s = fr.2 / f.width() as f32;
        let over = fr.0 < p.0 - 0.5 || fr.1 < p.1 - 0.5 || fr.0 + fr.2 > p.0 + p.2 + 0.5 || fr.1 + fr.3 > p.1 + p.3 + 0.5;
        let mask = if over { clip(map, rrect(p.0, p.1, p.2, p.3, 10.0)) } else { None };
        // на весь экран видео при игре растягивается без сглаживания: иначе не успевает за кадрами
        let quality = if self.playing && self.big.is_some() { FilterQuality::Nearest } else { FilterQuality::Bilinear };
        map.draw_pixmap(0, 0, f.as_ref(), &PixmapPaint { quality, ..PixmapPaint::default() }, Transform::from_row(s, 0.0, 0.0, s, fr.0, fr.1), mask.as_ref());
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
        if let Some(p) = grid.finish() { map.stroke_path(&p, &paint(255, 255, 255, 60), &Stroke { width: 0.8, ..Stroke::default() }, Transform::identity(), None); }
        // тонкая граница: край кадра виден точно
        if let Some(rect) = Rect::from_xywh(l, t, w, h) { map.stroke_path(&PathBuilder::from_rect(rect), &paint(255, 255, 255, 235), &Stroke { width: 1.0, ..Stroke::default() }, Transform::identity(), None); }
        // стороны: короткие планки посередине, у каждой своя
        for (cx, cy, horizontal) in [(l + w / 2.0, t, true), (l + w / 2.0, t + h, true), (l, t + h / 2.0, false), (l + w, t + h / 2.0, false)] {
            let (bw, bh) = if horizontal { (24.0, 5.0) } else { (5.0, 24.0) };
            if let Some(path) = rrect(cx - bw / 2.0, cy - bh / 2.0, bw, bh, 2.5) {
                map.fill_path(&path, &paint(accent.0, accent.1, accent.2, 255), FillRule::Winding, Transform::identity(), None);
                map.stroke_path(&path, &paint(255, 255, 255, 255), &Stroke { width: 1.0, ..Stroke::default() }, Transform::identity(), None);
            }
        }
        for (cx, cy) in [(l, t), (l + w, t), (l + w, t + h), (l, t + h)] {
            if let Some(c) = PathBuilder::from_circle(cx, cy, 5.5) {
                map.fill_path(&c, &paint(accent.0, accent.1, accent.2, 255), FillRule::Winding, Transform::identity(), None);
                map.stroke_path(&c, &paint(255, 255, 255, 255), &Stroke { width: 1.4, ..Stroke::default() }, Transform::identity(), None);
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
        if trim { for y in [s.1, s.1 + s.3 - 2.0] { if let Some(r) = Rect::from_xywh(a, y, (b - a).max(1.0), 2.0) { fillr(map, r, &acc, None); } } }
        if trim { for x in [a, b] {
            fill(map, rrect(x - 3.0, s.1 - 4.0, 6.0, s.3 + 8.0, 2.5), paint(accent.0, accent.1, accent.2, 255));
        } }
        // момент, который сейчас виден в просмотре: белая линия поверх всего
        let px = self.tx(self.pos.clamp(0.0, self.dur));
        for (w, a) in [(3.0, 90), (1.5, 255)] {
            if let Some(r) = Rect::from_xywh(px - w / 2.0, s.1 - 7.0, w, s.3 + 14.0) { fillr(map, r, &paint(if a == 90 { 0 } else { 255 }, if a == 90 { 0 } else { 255 }, if a == 90 { 0 } else { 255 }, a), None); }
        }
    }
}

/// пометки поверх прямоугольника r (доли кадра -> пиксели); толщина зависит от ширины кадра
pub fn draw_marks(map: &mut Pixmap, marks: &[&Mark], r: R, mask: Option<&Mask>, font: Option<&FontVec>) {
    for m in marks {
        let pt = |p: &(f32, f32)| (r.0 + p.0 * r.2, r.1 + p.1 * r.3);
        match m.tool {
            8 => {
                if let (Some(a), Some(c)) = (m.pts.first(), m.pts.last()) { let (a, c) = (pt(a), pt(c)); mosaic(map, a, c, r.2 / 220.0); }
                continue;
            }
            7 => {
                if let (Some(f), Some(p)) = (font, m.pts.first()) {
                    let (x, y) = pt(p);
                    let px = (r.2 * 0.032).max(12.0);
                    let shown = if m.live { format!("{}|", m.text) } else { m.text.clone() };
                    let max = (r.0 + r.2 - x).max(40.0);
                    // тонкая тень другого тона, чтобы надпись читалась на любом фоне
                    let light = (m.color[0] as u32 * 3 + m.color[1] as u32 * 6 + m.color[2] as u32) / 10 > 140;
                    let sh = (px * 0.05).max(1.0);
                    let shade = if light { 0 } else { 255 };
                    text_at(map, f, &shown, x + sh, y + sh, px, [shade, shade, shade, 140], max, false);
                    text_at(map, f, &shown, x, y, px, [m.color[0], m.color[1], m.color[2], 255], max, false);
                }
                continue;
            }
            _ => {}
        }
        let mut b = PathBuilder::new();
        let (width, alpha, cap) = match m.tool { 3 => (r.2 * 0.026, 110, LineCap::Butt), 4 | 5 => (r.2 * crate::pdfsign::PEN, 255, LineCap::Round), 1 => (r.2 * 0.006, 255, LineCap::Round), _ => (r.2 * 0.005, 255, LineCap::Round) };
        match m.tool {
            2 | 6 => if let (Some(a), Some(c)) = (m.pts.first(), m.pts.last()) {
                let (a, c) = (pt(a), pt(c));
                if let Some(rect) = Rect::from_ltrb(a.0.min(c.0), a.1.min(c.1), a.0.max(c.0).max(a.0.min(c.0) + 1.0), a.1.max(c.1).max(a.1.min(c.1) + 1.0)) {
                    if m.tool == 6 { b.push_oval(rect); } else { b.push_rect(rect); }
                }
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
            let color = paint(m.color[0], m.color[1], m.color[2], alpha);
            if m.fill && matches!(m.tool, 2 | 6) { map.fill_path(&path, &color, FillRule::Winding, Transform::identity(), mask); }
            else { map.stroke_path(&path, &color, &Stroke { width: width.max(2.0), line_cap: cap, line_join: LineJoin::Round, ..Stroke::default() }, Transform::identity(), mask); }
        }
    }
}

/// мозаика: крупные квадраты среднего цвета, прочитать нельзя; блок не меньше трети меньшей стороны
fn mosaic(map: &mut Pixmap, a: (f32, f32), c: (f32, f32), min_block: f32) {
    let (w, h) = (map.width() as i32, map.height() as i32);
    let (l, r) = ((a.0.min(c.0).floor() as i32).clamp(0, w), (a.0.max(c.0).ceil() as i32).clamp(0, w));
    let (t, b) = ((a.1.min(c.1).floor() as i32).clamp(0, h), (a.1.max(c.1).ceil() as i32).clamp(0, h));
    if r - l < 2 || b - t < 2 { return; }
    let block = (((r - l).min(b - t) as f32 / 3.0).max(min_block).max(4.0)) as i32;
    let data = map.pixels_mut();
    let mut by = t;
    while by < b {
        let mut bx = l;
        while bx < r {
            let (ex, ey) = ((bx + block).min(r), (by + block).min(b));
            let (mut sum, mut n) = ([0u32; 4], 0u32);
            for y in by..ey { for x in bx..ex { let p = data[(y * w + x) as usize]; sum[0] += p.red() as u32; sum[1] += p.green() as u32; sum[2] += p.blue() as u32; sum[3] += p.alpha() as u32; n += 1; } }
            if let Some(avg) = PremultipliedColorU8::from_rgba((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, (sum[3] / n) as u8) {
                for y in by..ey { for x in bx..ex { data[(y * w + x) as usize] = avg; } }
            }
            bx += block;
        }
        by += block;
    }
}

/// кадр, повёрнутый на четверть оборота по часовой стрелке
pub fn rot_cw(m: &Pixmap) -> Pixmap {
    let (w, h) = (m.width() as usize, m.height() as usize);
    let mut out = Pixmap::new(h as u32, w as u32).expect("pixmap");
    let (src, dst) = (m.pixels(), out.pixels_mut());
    for y in 0..h { for x in 0..w { dst[x * h + (h - 1 - y)] = src[y * w + x]; } }
    out
}

/// значок поворота: почти полная окружность с треугольной стрелкой; вправо - по часовой, влево - зеркально
fn turn_icon(map: &mut Pixmap, r: R, cw: bool, on: bool, ink: [u8; 4]) {
    fill(map, rrect(r.0, r.1, r.2, r.3, 8.0), paint(ink[0], ink[1], ink[2], if on { 26 } else { 10 }));
    let (cx, cy) = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0 + 0.5);
    let k = if cw { 1.0f32 } else { -1.0 };
    let (rad, a0, sweep) = (7.0f32, 35.0f32.to_radians(), 255.0f32.to_radians());
    let col = paint(ink[0], ink[1], ink[2], if on { 235 } else { 80 });
    let mut b = PathBuilder::new();
    for i in 0..=24 {
        let a = a0 + sweep * i as f32 / 24.0;
        let (x, y) = (cx + k * rad * a.cos(), cy + rad * a.sin());
        if i == 0 { b.move_to(x, y) } else { b.line_to(x, y) }
    }
    if let Some(p) = b.finish() { map.stroke_path(&p, &col, &Stroke { width: 2.0, line_cap: LineCap::Butt, line_join: LineJoin::Round, ..Stroke::default() }, Transform::identity(), None); }
    // стрелка на конце дуги смотрит по ходу вращения
    let end = a0 + sweep;
    let (px, py) = (cx + k * rad * end.cos(), cy + rad * end.sin());
    let (tx, ty) = (-k * end.sin(), end.cos());
    let (nx, ny) = (-ty, tx);
    let mut head = PathBuilder::new();
    head.move_to(px + tx * 5.0, py + ty * 5.0);
    head.line_to(px - tx * 1.5 + nx * 4.0, py - ty * 1.5 + ny * 4.0);
    head.line_to(px - tx * 1.5 - nx * 4.0, py - ty * 1.5 - ny * 4.0);
    head.close();
    if let Some(p) = head.finish() { map.fill_path(&p, &col, FillRule::Winding, Transform::identity(), None); }
}

/// пометки на полном кадре: возвращает готовую картинку
pub fn export_marks(img: image::DynamicImage, marks: &[Mark]) -> Option<image::DynamicImage> {
    let rgba = img.to_rgba8();
    let mut map = to_pixmap(&rgba)?;
    let all: Vec<&Mark> = marks.iter().collect();
    draw_marks(&mut map, &all, (0.0, 0.0, rgba.width() as f32, rgba.height() as f32), None, crate::draw::FONT.get());
    let mut out = image::RgbaImage::new(rgba.width(), rgba.height());
    for (to, from) in out.pixels_mut().zip(map.pixels()) { let c = from.demultiply(); *to = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]); }
    Some(image::DynamicImage::ImageRgba8(out))
}

pub(crate) fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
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
        let mut sheet = Pixmap::new(W as u32 * 3, 1240).unwrap();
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
                e.marks = vec![Mark { tool: 0, color: MARK_COLORS[0], pts: vec![(0.1, 0.2), (0.3, 0.5), (0.5, 0.3)], page: 0, ..Default::default() }, Mark { tool: 1, color: MARK_COLORS[1], pts: vec![(0.6, 0.2), (0.9, 0.6)], page: 0, ..Default::default() },
                    Mark { tool: 2, color: MARK_COLORS[2], pts: vec![(0.2, 0.6), (0.5, 0.9)], page: 0, ..Default::default() }, Mark { tool: 3, color: MARK_COLORS[3], pts: vec![(0.1, 0.8), (0.9, 0.85)], page: 0, ..Default::default() }];
                e.tool = 1; e.color = 1;
            }
            let one = e.render(&font, 4, (240, 122, 28), 150);
            sheet.draw_pixmap(((i % 3) as u32 * W as u32) as i32, (i / 3) as i32 * 620, one.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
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
        e.marks = vec![Mark { tool: 4, color: MARK_COLORS[3], pts: (0..40).map(|k| (0.25 + k as f32 * 0.012, 0.7 + (k as f32 * 0.5).sin() * 0.02)).collect(), page: 0, ..Default::default() }];
        e.render(&font, 4, (240, 122, 28), 150).save_png("/tmp/preview_sign.png").unwrap();
    }

    fn font() -> Option<ab_glyph::FontVec> { ab_glyph::FontVec::try_from_vec(std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").ok()?).ok() }

    fn photo_ed(mode: Mode) -> Ed {
        let mut e = Ed::new(1, "a.png".into(), mode, 0);
        let mut page = Pixmap::new(800, 600).unwrap();
        page.fill(Color::WHITE);
        e.set_frame(page);
        e
    }

    fn px(img: &image::DynamicImage, x: u32, y: u32) -> [u8; 3] { let p = img.to_rgba8().get_pixel(x, y).0; [p[0], p[1], p[2]] }

    #[test]
    fn rectangle_circle_fill_and_text_are_drawn() {
        let white = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(400, 300, image::Rgba([255, 255, 255, 255])));
        let red = [235, 72, 72];
        let marks = vec![
            Mark { tool: 2, color: red, pts: vec![(0.1, 0.1), (0.4, 0.4)], fill: true, ..Default::default() },
            Mark { tool: 2, color: red, pts: vec![(0.5, 0.1), (0.9, 0.4)], ..Default::default() },
            Mark { tool: 6, color: red, pts: vec![(0.1, 0.55), (0.4, 0.95)], fill: true, ..Default::default() },
        ];
        let out = export_marks(white, &marks).unwrap();
        assert_eq!(px(&out, 100, 60), red, "залитый прямоугольник сплошной");
        assert_eq!(px(&out, 280, 60), [255, 255, 255], "рамка внутри пустая");
        assert_eq!(px(&out, 100, 205), red, "залитый круг сплошной");
        assert_eq!(px(&out, 42, 168), [255, 255, 255], "угол описанного прямоугольника вне круга");
        // надпись
        if let Some(f) = font() {
            let _ = crate::draw::FONT.set(f);
            let white = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(400, 300, image::Rgba([255, 255, 255, 255])));
            let out = export_marks(white, &[Mark { tool: 7, color: [20, 20, 20], pts: vec![(0.1, 0.5)], text: "Пароль".into(), ..Default::default() }]).unwrap().to_rgba8();
            assert!(out.pixels().any(|p| p.0[0] < 120), "текст нарисован");
        }
    }

    #[test]
    fn hide_mark_makes_text_unreadable() {
        // полосы, как строка текста: после мозаики соседние точки внутри блока одинаковы и серые
        let stripes = image::RgbaImage::from_fn(400, 300, |x, _| if (x / 2) % 2 == 0 { image::Rgba([0, 0, 0, 255]) } else { image::Rgba([255, 255, 255, 255]) });
        let out = export_marks(image::DynamicImage::ImageRgba8(stripes), &[Mark { tool: 8, pts: vec![(0.1, 0.1), (0.6, 0.3)], ..Default::default() }]).unwrap();
        let (a, b) = (px(&out, 100, 60), px(&out, 101, 60));
        assert_eq!(a, b);
        assert!(a[0] > 60 && a[0] < 200, "усреднённый серый, а не чёрно-белые полосы: {a:?}");
        assert_eq!(px(&out, 380, 280), [0, 0, 0].map(|_| if (380 / 2) % 2 == 0 { 0 } else { 255 }), "вне рамки картинка не тронута");
    }

    #[test]
    fn text_tool_types_and_empty_text_vanishes() {
        let mut e = photo_ed(Mode::Mark);
        let c = e.mark_chip(5);
        e.down(c.0 + 5.0, c.1 + 5.0);
        assert_eq!(e.tool, 7);
        let f = e.frame_rect();
        e.down(f.0 + f.2 * 0.3, f.1 + f.3 * 0.3);
        e.up();
        assert_eq!(e.editing, Some(0));
        for ch in "Привет".chars() { assert!(e.typed(ch)); }
        e.key(0x08, false, false);
        assert_eq!(e.marks[0].text, "Приве");
        assert_eq!(e.key(0x0D, false, false), None, "Enter заканчивает набор, а не сохраняет");
        assert_eq!(e.editing, None);
        assert!(!e.marks[0].live);
        // пустая надпись пропадает и не оставляет шаг отмены
        let before = e.hist.len();
        e.down(f.0 + f.2 * 0.6, f.1 + f.3 * 0.6);
        e.up();
        e.down(f.0 + f.2 * 0.1, f.1 + f.3 * 0.9);
        e.up();
        e.key(0x1B, false, false);
        assert_eq!(e.marks.len(), 1, "обе пустые надписи пропали, осталась первая");
        assert_eq!(e.marks[0].text, "Приве");
        assert_eq!(e.hist.len(), before);
    }

    #[test]
    fn hide_tool_clicks_and_drags_over_words() {
        use crate::privacy::Word;
        let mut e = photo_ed(Mode::Mark);
        e.ocr = 2;
        let w = |t: &str, x: f32, y: f32| Word { text: t.into(), x, y, w: 100.0, h: 30.0 };
        e.set_words(vec![vec![w("логин", 80.0, 60.0), w("пароль:", 200.0, 60.0), w("qwerty", 320.0, 60.0)], vec![w("конец", 80.0, 140.0)]], 800.0, 600.0);
        assert_eq!(e.ocr, 2);
        let c = e.mark_chip(6);
        e.down(c.0 + 5.0, c.1 + 5.0);
        assert_eq!(e.tool, 8);
        assert!(!e.want_ocr, "слова уже найдены, повторный поиск не нужен");
        let f = e.frame_rect();
        let at = |x: f32, y: f32| (f.0 + x / 800.0 * f.2, f.1 + y / 600.0 * f.3);
        // щелчок по слову закрывает его, второй щелчок открывает
        let p = at(370.0, 75.0);
        e.down(p.0, p.1); e.up();
        assert_eq!(e.marks.len(), 1);
        e.down(p.0, p.1); e.up();
        assert_eq!(e.marks.len(), 0);
        // протяжка слева направо через два слова строки: одна рамка
        let (a, b) = (at(130.0, 75.0), at(250.0, 75.0));
        e.down(a.0, a.1); e.moved(b.0, b.1); e.up();
        assert_eq!(e.marks.len(), 1);
        // протяжка на вторую строку: по рамке на строку
        let (a, b) = (at(130.0, 75.0), at(130.0, 155.0));
        e.down(a.0, a.1); e.moved(b.0, b.1); e.up();
        assert_eq!(e.marks.len(), 3);
        // пустое место: ручная рамка
        let (a, b) = (at(600.0, 400.0), at(700.0, 500.0));
        e.down(a.0, a.1); e.moved(b.0, b.1); e.up();
        assert_eq!(e.marks.len(), 4);
        e.undo();
        assert_eq!(e.marks.len(), 3);
    }

    #[test]
    fn hide_tool_asks_for_words_once() {
        let mut e = photo_ed(Mode::Mark);
        let c = e.mark_chip(6);
        e.down(c.0 + 5.0, c.1 + 5.0);
        assert!(e.want_ocr && e.ocr == 1);
        e.want_ocr = false;
        e.down(c.0 + 5.0, c.1 + 5.0);
        assert!(!e.want_ocr);
    }

    #[test]
    fn frame_turns_and_undo_turns_back() {
        let mut e = photo_ed(Mode::Crop);
        e.crop = [0.1, 0.1, 0.5, 0.5];
        let b = e.turn_btn(true);
        e.down(b.0 + 5.0, b.1 + 5.0);
        let f = e.frame.as_ref().unwrap();
        assert_eq!((f.width(), f.height(), e.rot), (600, 800, 1));
        assert!((e.crop[0] - 0.4).abs() < 1e-6 && e.crop[2] == 0.5, "рамка повернулась вместе с картинкой: {:?}", e.crop);
        let b = e.turn_btn(false);
        e.down(b.0 + 5.0, b.1 + 5.0);
        assert_eq!((e.frame.as_ref().unwrap().width(), e.rot), (800, 0));
        e.undo();
        assert_eq!((e.frame.as_ref().unwrap().width(), e.rot), (600, 1), "шаг назад возвращает поворот");
        e.undo();
        assert_eq!((e.frame.as_ref().unwrap().width(), e.rot), (800, 0));
        // кадр видео приходит в исходном виде и поворачивается так же
        e.turn(true);
        let mut raw = Pixmap::new(800, 600).unwrap();
        raw.fill(Color::WHITE);
        e.set_frame(raw);
        assert_eq!(e.frame.as_ref().unwrap().width(), 600);
    }

    #[test]
    fn rotation_is_clockwise() {
        let mut m = Pixmap::new(3, 2).unwrap();
        m.pixels_mut()[0] = PremultipliedColorU8::from_rgba(255, 0, 0, 255).unwrap();
        let r = rot_cw(&m);
        assert_eq!((r.width(), r.height()), (2, 3));
        // верхний левый угол уходит в верхний правый
        assert_eq!(r.pixels()[1].red(), 255);
    }

    #[test]
    fn preview_mark_tools() {
        let Some(f) = font() else { return };
        let mut e = photo_ed(Mode::Mark);
        let mut page = Pixmap::new(1000, 600).unwrap();
        page.fill(Color::from_rgba8(236, 238, 244, 255));
        e.frame = Some(page);
        e.tool = 8;
        e.ocr = 2;
        use crate::privacy::Word;
        let w = |t: &str, x: f32, y: f32, ww: f32| Word { text: t.into(), x, y, w: ww, h: 30.0 };
        e.set_words(vec![vec![w("Почта:", 120.0, 90.0, 110.0), w("mail@site.ru", 240.0, 90.0, 190.0)], vec![w("Пароль:", 120.0, 150.0, 120.0), w("Xk9fT2mQpL7z", 250.0, 150.0, 200.0)]], 1000.0, 600.0);
        e.marks = vec![
            Mark { tool: 2, color: MARK_COLORS[0], pts: vec![(0.1, 0.45), (0.4, 0.7)], fill: true, ..Default::default() },
            Mark { tool: 6, color: MARK_COLORS[3], pts: vec![(0.5, 0.45), (0.75, 0.85)], ..Default::default() },
            Mark { tool: 7, color: MARK_COLORS[5], pts: vec![(0.12, 0.8)], text: "Это текст".into(), ..Default::default() },
            Mark { tool: 8, pts: vec![(0.22, 0.12), (0.45, 0.22)], ..Default::default() },
        ];
        e.wsel = Some((3, 3));
        e.render(&f, 4, (240, 122, 28), 150).save_png("/tmp/preview_mark.png").unwrap();
        let mut c = photo_ed(Mode::Crop);
        c.turn(true);
        c.render(&f, 4, (240, 122, 28), 150).save_png("/tmp/preview_crop_turn.png").unwrap();
    }

    #[test]
    fn zoom_pan_and_clicks_outside_view() {
        let mut e = photo_ed(Mode::Mark);
        let f0 = e.frame_rect();
        let (x, y) = (f0.0 + f0.2 * 0.25, f0.1 + f0.3 * 0.25);
        e.wheel(x, y, 120, true, false);
        assert!(e.zoom > 1.0);
        let f = e.frame_rect();
        assert!(((x - f.0) / f.2 - 0.25).abs() < 0.01, "точка под курсором остаётся на месте");
        for _ in 0..30 { e.wheel(x, y, 120, true, false); }
        assert_eq!(e.zoom, 10.0);
        e.key(0x30, false, true);
        assert_eq!((e.zoom, e.pan), (1.0, (0.5, 0.5)));
        e.key(0xBB, true, true);
        assert!((e.zoom - 1.25).abs() < 1e-4, "Ctrl и плюс");
        e.key(0xBD, false, true);
        assert_eq!(e.zoom, 1.0, "Ctrl и минус возвращает масштаб");
        // увеличенный кадр шире просмотра: нажатие на панели инструментов не рисует
        for _ in 0..8 { e.wheel(x, y, 120, true, false); }
        let p = e.preview();
        e.down(p.0 + 10.0, p.1 + p.3 + 8.0);
        assert!(e.cur.is_none(), "вне просмотра рисовать нельзя");
        // перетаскивание средней кнопкой сдвигает кадр
        let before = e.pan;
        e.pan_start(300.0, 200.0);
        e.moved(240.0, 170.0);
        e.up();
        assert!(e.pan.0 > before.0 && e.pan.1 > before.1);
        // колесо без Ctrl прокручивает увеличенный кадр
        let py = e.pan.1;
        e.wheel(300.0, 200.0, -120, false, false);
        assert!(e.pan.1 > py);
    }

    #[test]
    fn frame_swatches_and_pixel_size() {
        let mut e = photo_ed(Mode::Crop);
        e.dims = (4000, 3000);
        assert_eq!(e.size_label(), "4000 × 3000");
        e.crop = [0.0, 0.0, 0.5, 0.5];
        assert_eq!(e.size_label(), "2000 × 1500");
        e.turn(true);
        assert_eq!(e.size_label(), "1500 × 2000", "после поворота стороны поменялись");
        let before = e.frame_rect();
        let (cx, cy) = e.fswatch(3);
        e.down(cx, cy);
        assert_eq!(e.fstyle, Some(2));
        assert!(e.frame_rect().2 < before.2, "вокруг кадра остаётся место под рамку");
        e.down(cx, cy);
        assert_eq!(e.fstyle, None, "повторный щелчок снимает рамку");
        let (nx, ny) = e.fswatch(0);
        e.down(cx, cy);
        e.down(nx, ny);
        assert_eq!(e.fstyle, None, "первый кружок - без рамки");
    }

    #[test]
    fn fill_belongs_to_shapes_only() {
        let mut e = photo_ed(Mode::Mark);
        let c = e.mark_chip(7);
        e.down(c.0 + 5.0, c.1 + 5.0);
        assert!(!e.fill, "у пера заливки нет");
        let rect = e.mark_chip(2);
        e.down(rect.0 + 5.0, rect.1 + 5.0);
        e.down(c.0 + 5.0, c.1 + 5.0);
        assert!(e.fill);
        let f = e.frame_rect();
        e.down(f.0 + 50.0, f.1 + 50.0);
        e.moved(f.0 + 150.0, f.1 + 120.0);
        e.up();
        assert!(e.marks[0].fill && e.marks[0].tool == 2);
        // другой инструмент заливку не наследует
        let pen = e.mark_chip(0);
        e.down(pen.0 + 5.0, pen.1 + 5.0);
        e.down(f.0 + 10.0, f.1 + 200.0);
        e.moved(f.0 + 60.0, f.1 + 230.0);
        e.up();
        assert!(e.marks.last().is_some_and(|m| m.tool == 0 && !m.fill), "перо заливку не получает");
    }

    #[test]
    fn header_buttons_are_not_window_handle() {
        let c = photo_ed(Mode::Crop);
        assert!(!c.caption(30.0, 20.0) && !c.caption(70.0, 20.0), "назад и вперёд кликаются");
        assert!(c.caption(300.0, 20.0));
        assert!(!c.caption(W - 20.0, 20.0), "крестик кликается");
        assert!(!c.caption(300.0, 60.0));
        let p = Ed::new(1, "a.mp4".into(), Mode::Play, 0);
        assert!(p.caption(30.0, 20.0), "у плеера слева кнопок нет");
    }

    #[test]
    fn preview_mark_frame_zoom() {
        let Some(f) = font() else { return };
        let mut e = photo_ed(Mode::Mark);
        let mut page = Pixmap::new(1000, 600).unwrap();
        page.fill(Color::from_rgba8(236, 238, 244, 255));
        e.frame = Some(page);
        e.tool = 2;
        e.fill = true;
        e.fstyle = Some(0);
        e.marks = vec![
            Mark { tool: 2, color: MARK_COLORS[0], pts: vec![(0.1, 0.2), (0.4, 0.5)], fill: true, ..Default::default() },
            Mark { tool: 6, color: MARK_COLORS[3], pts: vec![(0.5, 0.3), (0.8, 0.8)], ..Default::default() },
            Mark { tool: 7, color: MARK_COLORS[5], pts: vec![(0.12, 0.7)], text: "Текст на кадре".into(), ..Default::default() },
        ];
        e.render(&f, 4, (240, 122, 28), 150).save_png("/tmp/preview_mark_frame.png").unwrap();
        e.fstyle = None;
        e.zoom_at(400.0, 250.0, 3.0);
        e.render(&f, 4, (240, 122, 28), 150).save_png("/tmp/preview_mark_zoom.png").unwrap();
        let mut c = photo_ed(Mode::Crop);
        let mut page = Pixmap::new(1000, 600).unwrap();
        page.fill(Color::from_rgba8(236, 238, 244, 255));
        c.frame = Some(page);
        c.dims = (4032, 2268);
        c.fstyle = Some(1);
        c.crop = [0.1, 0.1, 0.8, 0.8];
        c.render(&f, 4, (240, 122, 28), 150).save_png("/tmp/preview_crop_frame.png").unwrap();
    }

    #[test]
    fn crop_sides_move_alone() {
        let mut e = photo_ed(Mode::Crop);
        e.crop = [0.2, 0.2, 0.6, 0.6];
        e.ratio = 2;
        let (l, t, _w, h) = e.crop_px();
        // левая сторона посередине: тянется только она, пропорция освобождается
        e.down(l + 1.0, t + h / 2.0);
        assert!(matches!(e.drag, Drag::Edge(0)));
        e.moved(l - 40.0, t + h / 2.0 + 30.0);
        e.up();
        assert!(e.crop[0] < 0.2 && (e.crop[1] - 0.2).abs() < 1e-5 && (e.crop[1] + e.crop[3] - 0.8).abs() < 1e-5 && (e.crop[0] + e.crop[2] - 0.8).abs() < 1e-5);
        assert_eq!(e.ratio, 0);
        // нижняя и верхняя
        let (l, t, w, h) = e.crop_px();
        e.down(l + w / 2.0, t + h);
        assert!(matches!(e.drag, Drag::Edge(3)));
        e.moved(l + w / 2.0, t + h - 50.0);
        e.up();
        assert!(e.crop[1] + e.crop[3] < 0.8);
        // не схлопывается
        let (l, t, w, h) = e.crop_px();
        e.down(l + w, t + h / 2.0);
        e.moved(l - 500.0, t + h / 2.0);
        e.up();
        assert!(e.crop[2] >= 0.02 - 1e-6);
        // угол по-прежнему важнее стороны
        let (l, t, ..) = e.crop_px();
        e.down(l + 1.0, t + 1.0);
        assert!(matches!(e.drag, Drag::Corner(..)));
        e.up();
    }

    #[test]
    fn audio_track_buttons_pick_all_or_one() {
        for mode in [Mode::Trim, Mode::Play, Mode::Crop] {
            let mut e = Ed::new(1, "a.mp4".into(), mode, 1);
            e.dur = 10.0;
            e.end = 10.0;
            assert!(!e.has_track_chip(), "одна дорожка: выбирать нечего");
            e.atracks = 2;
            assert!(e.has_track_chip());
            assert_eq!((e.atrack, e.keep_track(), e.play_track()), (None, None, None), "по умолчанию «Все»: сохраняются и звучат все");
            assert_eq!(e.track_buttons(), 3, "Все, 1, 2");
            let c = e.track_btn(2);
            e.down(c.0 + 5.0, c.1 + 5.0);
            assert_eq!((e.atrack, e.keep_track(), e.play_track()), (Some(1), Some(1), Some(1)), "{mode:?}: вторая дорожка");
            let c = e.track_btn(1);
            e.down(c.0 + 5.0, c.1 + 5.0);
            assert_eq!(e.keep_track(), Some(0));
            let c = e.track_btn(0);
            e.down(c.0 + 5.0, c.1 + 5.0);
            assert_eq!(e.keep_track(), None);
        }
        // больше пяти дорожек: «…» перебирает остальные
        let mut e = Ed::new(1, "a.mp4".into(), Mode::Trim, 1);
        e.atracks = 8;
        assert_eq!(e.track_buttons(), 7);
        let more = e.track_btn(6);
        for want in [5, 6, 7, 5] { e.down(more.0 + 5.0, more.1 + 5.0); assert_eq!(e.atrack, Some(want)); }
        let first = e.track_btn(1);
        assert!(first.0 + first.2 < e.cancel().0, "кнопки не заходят на «Отмена»");
        assert!(more.0 + more.2 < e.cancel().0);
    }

    #[test]
    fn window_can_be_maximized_and_layout_follows() {
        let mut e = Ed::new(1, "a.mp4".into(), Mode::Trim, 1);
        let (w0, h0, prev0) = (e.width(), e.height(), e.preview());
        let strip0 = e.strip();
        assert_eq!((w0, h0), (W, 490.0));
        assert_eq!((strip0.1, prev0.3), (338.0, 270.0), "обычный размер не изменился");
        e.big = Some((1400.0, 900.0));
        assert_eq!((e.width(), e.height()), (1400.0, 900.0));
        assert!(e.preview().2 > prev0.2 && e.preview().3 > prev0.3);
        assert!(e.strip().1 > e.preview().1 + e.preview().3, "шкала под просмотром");
        assert!(e.save().0 + e.save().2 < 1400.0 && e.close().0 > 1300.0);
        // кнопки сворачивания и развёртывания
        let m = e.min_btn(); let x = e.max_btn();
        assert_eq!(e.down(m.0 + 5.0, m.1 + 5.0), Some(Cmd::Minimize));
        assert_eq!(e.down(x.0 + 5.0, x.1 + 5.0), Some(Cmd::Maximize));
        assert!(!e.caption(m.0 + 5.0, 20.0) && e.caption(400.0, 20.0));
        if let Some(f) = font() { let sheet = e.render(&f, 4, (240, 122, 28), 150); assert_eq!((sheet.width(), sheet.height()), (1400, 900)); }
        // громкость не растягивается
        let mut v = Ed::new(1, "a.mp3".into(), Mode::Volume, 2);
        assert!(!v.can_resize());
        assert_eq!(v.down(v.width() - 100.0, 20.0), None);
    }

    #[test]
    fn preview_tracks() {
        let Some(f) = font() else { return };
        let mut sheet = Pixmap::new(W as u32 * 2, 1100).unwrap();
        let mut at = (0i32, 0i32);
        for (mode, tracks, pick) in [(Mode::Play, 2usize, None), (Mode::Trim, 3, Some(1usize)), (Mode::Crop, 2, Some(0)), (Mode::Play, 8, Some(6))] {
            let mut e = Ed::new(1, "clip.mp4".into(), mode, 1);
            e.dur = 180.3; e.end = 180.3; e.pos = 1.6;
            e.atracks = tracks; e.atrack = pick;
            let mut page = Pixmap::new(960, 540).unwrap();
            page.fill(Color::from_rgba8(60, 70, 90, 255));
            e.frame = Some(page);
            let one = e.render(&f, 4, (127, 10, 253), 150);
            sheet.draw_pixmap(at.0, at.1, one.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            at.0 += W as i32;
            if at.0 >= 2 * W as i32 { at = (0, at.1 + 560); }
        }
        sheet.save_png("/tmp/preview_tracks.png").unwrap();
    }

    #[test]
    fn turn_is_animated_then_settles() {
        let mut e = photo_ed(Mode::Crop);
        e.turn(true);
        assert!(e.spinning().is_some() && e.animating(), "поворот идёт на экране, а не мгновенно");
        // логика не ждёт анимацию: кадр уже повёрнут
        assert_eq!((e.frame.as_ref().unwrap().width(), e.rot), (600, 1));
        e.spin = Some((true, std::time::Instant::now() - std::time::Duration::from_millis(400)));
        assert!(e.spinning().is_none() && e.animating() && !e.animating(), "после поворота ещё один кадр");
        assert!(e.spin.is_none());
        if let Some(f) = font() {
            e.turn(false);
            e.spin = Some((false, std::time::Instant::now() - std::time::Duration::from_millis(70)));
            e.render(&f, 4, (127, 10, 253), 150).save_png("/tmp/preview_spin.png").unwrap();
        }
    }

    #[test]
    fn turn_keeps_crop_on_the_same_place_of_the_picture() {
        let mut e = Ed::new(1, "a.png".into(), Mode::Crop, 0);
        e.set_frame(Pixmap::new(400, 200).unwrap());
        e.crop = [0.1, 0.2, 0.3, 0.4];
        e.turn(true);
        assert!(e.crop.iter().zip([0.4, 0.1, 0.4, 0.3]).all(|(a, b)| (a - b).abs() < 1e-6), "{:?}", e.crop);
        e.turn(false);
        assert!(e.crop.iter().zip([0.1, 0.2, 0.3, 0.4]).all(|(a, b)| (a - b).abs() < 1e-6), "{:?}", e.crop);
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(e.animating(), "после поворота нужен последний кадр с сеткой");
        assert!(!e.animating());
    }

    #[test]
    fn save_arrow_opens_menu_and_escape_leaves_fullscreen_first() {
        let mut e = Ed::new(1, "a.png".into(), Mode::Crop, 0);
        e.set_frame(Pixmap::new(400, 200).unwrap());
        let mid = |r: R| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
        for (i, to) in [Save::Copy, Save::Replace, Save::Clip].into_iter().enumerate() {
            let (x, y) = mid(e.arrow());
            assert_eq!(e.down(x, y), None);
            assert!(e.menu);
            let (x, y) = mid(e.menu_item(i));
            assert_eq!(e.down(x, y), Some(Cmd::Save(to)));
        }
        let (x, y) = mid(e.save());
        assert_eq!(e.down(x, y), Some(Cmd::Save(Save::Copy)));
        e.big = Some((1920.0, 1080.0));
        e.menu = true;
        assert_eq!(e.key(0x1B, false, false), None);
        assert_eq!(e.key(0x1B, false, false), Some(Cmd::Maximize));
        e.big = None;
        assert_eq!(e.key(0x1B, false, false), Some(Cmd::Close));
        if let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") {
            let f = FontVec::try_from_vec(bytes).unwrap();
            e.menu = true;
            e.render(&f, 1, (127, 10, 253), 238).save_png("/tmp/preview_menu.png").unwrap();
            e.big = Some((2560.0, 1440.0));
            let t = Instant::now();
            for _ in 0..10 { e.render(&f, 1, (127, 10, 253), 238); }
            println!("2560x1440: {:?}", t.elapsed() / 10);
        }
    }

    #[test]
    fn fullscreen_playback_cost() {
        let Ok(bytes) = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else { return };
        let f = FontVec::try_from_vec(bytes).unwrap();
        let mut e = Ed::new(1, "a.mp4".into(), Mode::Play, 1);
        (e.dur, e.end, e.playing) = (10.0, 10.0, true);
        e.set_frame(Pixmap::new(854, 480).unwrap());
        for size in [(1920.0, 1080.0), (2560.0, 1440.0)] {
            e.big = Some(size);
            let t = Instant::now();
            for _ in 0..10 { e.render(&f, 1, (127, 10, 253), 238); }
            println!("play {size:?}: {:?}", t.elapsed() / 10);
        }
    }

    #[test]
    fn clipboard_is_offered_only_for_pictures() {
        assert_eq!(Ed::new(1, "a.png".into(), Mode::Crop, 0).targets().len(), 3);
        assert_eq!(Ed::new(1, "a.mp4".into(), Mode::Crop, 1).targets(), [Save::Copy, Save::Replace]);
    }
}
