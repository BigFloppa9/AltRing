use crate::{desktop, draw::{self, Arc, Center}, editor::{self, Cmd, Ed, Mode}, items::{self, t, Item}, media, modules, panel, pdfsign, photo::{self, outer, sector}, settings, winrt};
use windows::{core::implement, Win32::{Foundation::{HWND as ComWnd, POINTL}, System::{Com::*, Ole::*, SystemServices::MODIFIERKEYS_FLAGS}}};
use std::{collections::HashMap, mem::zeroed, path::PathBuf, ptr::{null, null_mut}, sync::{Mutex, OnceLock, atomic::Ordering::Relaxed}};
use windows_sys::Win32::{Foundation::*, Globalization::GetUserDefaultUILanguage, Graphics::Gdi::*, System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW, Power::*},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}};

const TRAY: u32 = WM_APP + 1;
const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
use crate::icons::ACCENTS;

/// непрозрачность подложки по материалам: плотный, стекло, прозрачный
const MAT_A: [u8; 3] = [238, 150, 80];
fn body() -> u8 { MAT_A[MATERIAL.load(Relaxed).min(2)] }
fn accent_rgb() -> (u8, u8, u8) {
    let m = MOD_ACCENT.load(Relaxed);
    if m != 0 { return ((m >> 16) as u8, (m >> 8) as u8, m as u8); }
    let n = ACCENT.load(Relaxed); if n >= 7 { crate::icons::custom_rgb() } else { ACCENTS[n].1 } }
use crate::draw::FONT;
use crate::update;
static PALETTE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static THEME: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static ACCENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static MATERIAL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static CODECS: Mutex<Vec<Item>> = Mutex::new(Vec::new());

#[derive(Default)]
struct State { files: Vec<PathBuf>, ring: Vec<Item>, hover: Option<usize>, open: Option<usize>, sub: Option<usize>, visited: bool,
    estimates: Option<HashMap<&'static str, Option<u64>>>, dims: Option<(u32, u32)>, drag: u32, alpha: u32, up: u32, start: Option<(i32, i32)>, quick: bool, shown: Option<usize>, anim: f32, awake: bool, last: Option<usize>, pop: f32, fade: bool, leave: Option<usize>, leave_t: f32, wait: f32, skip: bool }

impl State {
    fn item(&self) -> Option<&Item> {
        match (self.sub, self.open, self.hover) {
            (Some(s), Some(o), _) => self.ring.get(o)?.sub.get(s),
            (_, _, Some(h)) => self.ring.get(h),
            _ => None,
        }
    }
    fn act(&self) -> Option<&'static str> { self.item().map(|i| i.act).filter(|a| !a.is_empty()) }
    fn mid(&self, i: usize) -> f64 { -90.0 + 360.0 / self.ring.len().max(1) as f64 * i as f64 }
    /// что под курсором: внешняя дуга, кольцо или центр
    fn track(&mut self, dx: i32, dy: i32) {
        let before = self.open;
        self.sub = self.open.and_then(|o| outer(dx, dy, self.mid(o), self.ring[o].sub.len()));
        self.hover = None;
        if self.sub.is_none() && !self.ring.is_empty() {
            self.hover = sector(dx, dy, self.ring.len());
            if let Some(h) = self.hover { self.open = (!self.ring[h].sub.is_empty()).then_some(h); }
            else if (dx as f64).hypot(dy as f64) < 63.0 { self.open = None; }
        }
        self.visited |= self.hover.is_some();
        // анимация начинается в том же кадре, где сменилась цель: иначе первый кадр рисуется уже «на полную»
        if self.open != before {
            // вернулись к сектору, пока его кружки ещё втягивались: продолжаем с того места, где они были
            let resume = self.leave.filter(|&l| Some(l) == self.open).map(|_| self.leave_t);
            if resume.is_some() { self.leave = None; }
            if let Some(b) = before { self.leave = Some(b); self.leave_t = self.anim; }
            self.anim = resume.unwrap_or(0.0);
            self.shown = self.open;
        }
        let over = self.hover.or(self.open);
        if self.last != over { self.last = over; self.pop = 0.0; }
    }
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
fn state() -> std::sync::MutexGuard<'static, State> { STATE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner()) }

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
unsafe fn down(key: u16) -> bool { GetAsyncKeyState(key as i32) < 0 }

fn setting(name: &str) -> usize { std::fs::read_to_string(media::data_dir().join(name)).ok().and_then(|s| s.parse().ok()).unwrap_or(0) }
fn save(name: &str, value: usize) {
    let _ = std::fs::create_dir_all(media::data_dir());
    let _ = std::fs::write(media::data_dir().join(name), value.to_string());
}

unsafe fn apply_language() {
    let lang = match setting("lang") {
        0 => match GetUserDefaultUILanguage() & 0x3ff { 0x19 => 0, 0x0a => 2, 0x07 => 3, 0x0c => 4, 0x10 => 5, _ => 1 },
        n => n - 1,
    };
    items::LANG.store(lang, Relaxed);
}

fn light() -> bool {
    match setting("theme") {
        1 => false,
        2 => true,
        _ => reg(&["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "/v", "AppsUseLightTheme"]) && {
            use std::os::windows::process::CommandExt;
            std::process::Command::new("reg").args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "/v", "AppsUseLightTheme"])
                .creation_flags(0x0800_0000).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("0x1"))
        },
    }
}

/// настройки читаются заранее: вызов reg при открытии кольца и давал задержку
fn refresh() {
    std::thread::spawn(|| { let theme = setting("theme"); THEME.store(theme, Relaxed); PALETTE.store(match theme { 0 => usize::from(light()), 1 => 0, 2 => 1, 3 => 2, 4 => 3, _ => 4 }, Relaxed); ACCENT.store(setting("accent").min(7), Relaxed); MATERIAL.store(setting("material").min(2), Relaxed); draw::STYLE.store(setting("style").min(4), Relaxed); editor::REPLACE.store(setting("replace") != 0, Relaxed); let c = setting("accent_rgb"); if c != 0 { crate::icons::CUSTOM.store(c as u32, Relaxed); } });
}

/// кадр целиком уходит в окно: без мерцания, с прозрачностью по пикселям
unsafe fn present(hwnd: HWND, palette: usize) {
    let Some(font) = FONT.get() else { return };
    let (map, alpha) = {
        let s = state();
        let name = match s.files.as_slice() { [f] => f.file_name().unwrap_or_default().to_string_lossy().into_owned(), l => format!("×{}", l.len()) };
        let size: u64 = s.files.iter().filter_map(|f| f.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum();
        let version = format!("AltRing v{}", env!("CARGO_PKG_VERSION"));
        let center = match (s.item(), s.act()) {
            _ if s.quick => Center::Brand(version),
            (Some(item), Some(act)) if matches!(act, "shrink" | "75" | "50" | "25" | "small" | "h264" | "hevc" | "av1" | "mb10" | "mb25" | "mb50") => {
                let scale = match act { "75" => 0.75, "50" => 0.5, "25" => 0.25, _ => 1.0 };
                let note = if item.label.ends_with('!') { t("нет кодека просмотра").to_string() }
                    else if let (Some((w, h)), true) = (s.dims, scale < 1.0) { format!("{w}×{h}→{}×{}", (w as f64 * scale) as u32, (h as f64 * scale) as u32) }
                    else { String::new() };
                Center::Shrink { name, old: size, new: s.estimates.as_ref().and_then(|m| m.get(act).copied().flatten()), note }
            }
            (Some(_), _) if !s.quick => Center::File { name, size },
            _ if s.visited => Center::Cancel,
            _ => Center::Empty,
        };
        let labels: Vec<&str> = s.ring.iter().map(|i| i.label.as_str()).collect();
        // галочка у выбранного: тема, цвет, материал и «не спать»
        let mark = |act: &str| match act.as_bytes() {
            b"awake" => s.awake,
            b"focus" => FOCUS.load(Relaxed) != 0,
            [kind @ (b't' | b'a' | b'm' | b's'), n @ b'0'..=b'9'] => { let n = (n - b'0') as usize; match kind { b't' => THEME.load(Relaxed) == n, b'a' => ACCENT.load(Relaxed) == n, b'm' => MATERIAL.load(Relaxed) == n, _ => draw::STYLE.load(Relaxed) == n } }
            _ => false,
        };
        let marks: Vec<bool> = s.ring.iter().map(|i| mark(i.act)).collect();
        let sub_marks: Vec<bool> = s.open.map_or(Vec::new(), |o| s.ring[o].sub.iter().map(|i| mark(i.act)).collect());
        let subs: Vec<&str> = s.open.map_or(Vec::new(), |o| s.ring[o].sub.iter().map(|i| i.label.as_str()).collect());
        let (old_marks, old_subs): (Vec<bool>, Vec<&str>) = match s.leave.filter(|&o| o < s.ring.len()) {
            Some(o) => (s.ring[o].sub.iter().map(|i| mark(i.act)).collect(), s.ring[o].sub.iter().map(|i| i.label.as_str()).collect()),
            None => (Vec::new(), Vec::new()),
        };
        // кнопки «Тема», «Цвет», «Материал» показывают то, что выбрано сейчас
        const TK: [&str; 6] = ["t0", "t1", "t2", "t3", "t4", "t5"];
        const AK: [&str; 8] = ["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7"];
        const MK: [&str; 3] = ["m0", "m1", "m2"];
        const SK: [&str; 5] = ["s0", "s1", "s2", "s3", "s4"];
        let key = |i: &Item| if i.label == t("Файл") { "file" } else if i.label == t("Ещё") || i.label == t("Утилиты") { "more" }
            else if i.act.is_empty() { match i.sub.first().map_or("", |c| c.act) { "t0" => TK[THEME.load(Relaxed).min(5)], "a0" => AK[ACCENT.load(Relaxed).min(7)], "m0" => MK[MATERIAL.load(Relaxed).min(2)], "s0" => SK[draw::STYLE.load(Relaxed).min(4)], other => other } } else { if i.act == "modinstall" { "zip" } else { modules::button(i.act).map_or(i.act, |(_, b)| b.icon) } };
        let icons: Vec<&str> = s.ring.iter().map(key).collect();
        let sub_icons: Vec<&str> = s.open.map_or(Vec::new(), |o| s.ring[o].sub.iter().map(key).collect());
        let old_icons: Vec<&str> = s.leave.filter(|&o| o < s.ring.len()).map_or(Vec::new(), |o| s.ring[o].sub.iter().map(key).collect());
        let arc = s.open.map(|o| Arc { mid: s.mid(o) as f32, labels: &subs, hover: s.sub, t: s.anim, icons: &sub_icons, marks: &sub_marks });
        let fading = s.leave.filter(|&o| o < s.ring.len()).map(|o| Arc { mid: s.mid(o) as f32, labels: &old_subs, hover: None, t: s.leave_t.max(0.0), icons: &old_icons, marks: &old_marks });
        let accent = accent_rgb();
        let ring = draw::ring(font, &labels, &icons, &marks, s.pop, s.hover.or(s.open), arc, fading, &center, palette, accent, body());
        if s.quick {
            // быстрое кольцо плавно проявляется и чуть вырастает; при закрытии так же плавно гаснет
            let t = s.alpha.min(255) as f32 / 255.0;
            let e = 1.0 - (1.0 - t).powi(3);
            let k = 0.9 + 0.1 * e;
            let mut out = tiny_skia::Pixmap::new(ring.width(), ring.height()).expect("pixmap");
            let c = ring.width() as f32 / 2.0;
            out.draw_pixmap(0, 0, ring.as_ref(), &tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() }, tiny_skia::Transform::from_row(k, 0.0, 0.0, k, c * (1.0 - k), c * (1.0 - k)), None);
            (out, (e * 255.0) as u8)
        } else { (ring, s.alpha.min(255) as u8) }
    };
    // полностью прозрачные пиксели пропускают мышь сквозь окно: у края экрана курсор стоит не над кольцом,
    // и окно не получало бы перетаскиваемый файл (кнопки не появлялись до наведения). Почти невидимые пиксели ловят мышь везде
    let mut map = map;
    for px in map.pixels_mut() { if px.alpha() == 0 { *px = tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, 1).expect("alpha"); } }
    blit(hwnd, &map, alpha);
}

/// вывод готового кадра в окно с прозрачностью
unsafe fn blit(hwnd: HWND, map: &tiny_skia::Pixmap, alpha: u8) {
    let (n, h) = (map.width() as i32, map.height() as i32);
    let screen = GetDC(null_mut());
    let dc = CreateCompatibleDC(screen);
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: n, biHeight: -h, biPlanes: 1, biBitCount: 32, ..zeroed() };
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if !bitmap.is_null() {
        let target = std::slice::from_raw_parts_mut(bits as *mut u8, (n * h * 4) as usize);
        for (to, from) in target.chunks_exact_mut(4).zip(map.data().chunks_exact(4)) { to.copy_from_slice(&[from[2], from[1], from[0], from[3]]); }
        let old = SelectObject(dc, bitmap);
        let (size, zero) = (SIZE { cx: n, cy: h }, POINT { x: 0, y: 0 });
        let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: 1 };
        UpdateLayeredWindow(hwnd, screen, null(), &size, dc, &zero, 0, &blend, ULW_ALPHA);
        SelectObject(dc, old);
        DeleteObject(bitmap);
    }
    DeleteDC(dc);
    ReleaseDC(null_mut(), screen);
}

/// кольцо целиком остаётся на экране: у края оно сдвигается внутрь
unsafe fn place(hwnd: HWND, p: POINT) {
    let mut info: MONITORINFO = zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut info);
    let w = info.rcWork;
    let x = (p.x - 240).clamp(w.left, (w.right - 480).max(w.left));
    let y = (p.y - 240).clamp(w.top, (w.bottom - 480).max(w.top));
    SetWindowPos(hwnd, HWND_TOPMOST, x, y, 480, 480, SWP_NOACTIVATE | SWP_SHOWWINDOW);
}

unsafe fn follow(hwnd: HWND, s: &mut State) {
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    ScreenToClient(hwnd, &mut p);
    s.track(p.x - 240, p.y - 240);
}


static LAST_TICK: Mutex<Option<std::time::Instant>> = Mutex::new(None);
static HIRES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// пока кольцо на экране, таймер Windows идёт с шагом 1 мс: иначе такт в 16 мс на деле выходит около 31 мс и анимация дёргается
unsafe fn hires(on: bool) {
    if HIRES.swap(on, Relaxed) != on { if on { windows_sys::Win32::Media::timeBeginPeriod(1); } else { windows_sys::Win32::Media::timeEndPeriod(1); } }
}
static INTERVAL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(30);

unsafe fn tick(hwnd: HWND) {
    focus_update();
    // анимации идут по реальному времени, поэтому плавны при любой частоте тактов
    let dt = { let mut g = LAST_TICK.lock().unwrap_or_else(|e| e.into_inner()); let now = std::time::Instant::now(); let d = g.map_or(0.016, |t| now.duration_since(t).as_secs_f32()).clamp(0.004, 0.07); *g = Some(now); d };
    let want = if IsWindowVisible(hwnd) != 0 { 16 } else { 30 };
    if INTERVAL.swap(want, Relaxed) != want { SetTimer(hwnd, 1, want, None); }
    let (mouse, alt) = (down(VK_LBUTTON), down(VK_MENU));
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    let visible = IsWindowVisible(hwnd) != 0;
    let win = down(VK_LWIN) || down(VK_RWIN);
    let mut s = state();
    s.anim = (s.anim + dt / 0.28).min(1.0);
    s.pop = (s.pop + dt / 0.18).min(1.0);
    // кружки прежнего сектора втягиваются обратно чуть быстрее, чем выезжали
    if s.leave.is_some() { s.leave_t -= dt / 0.17; if s.leave_t <= 0.0 { s.leave = None; } }
    hires(IsWindowVisible(hwnd) != 0);
    if visible && s.quick {
        // кольцо живёт, пока удерживается хоть одна клавиша; закрытие только после 6 тактов без обеих
        if s.fade {
            s.alpha = s.alpha.saturating_sub(((dt / 0.2 * 255.0) as u32).max(1));
            let gone = s.alpha == 0;
            drop(s);
            if gone { ShowWindow(hwnd, SW_HIDE); } else { present(hwnd, PALETTE.load(Relaxed)); }
            return;
        }
        if alt || win { s.up = 0; s.alpha = (s.alpha + ((dt / 0.22 * 255.0) as u32).max(1)).min(255); follow(hwnd, &mut s); flow(&s, dt); drop(s); present(hwnd, PALETTE.load(Relaxed)); return; }
        s.up += (dt * 1000.0) as u32;
        if s.up > 180 {
            // действие выполняется сразу, кольцо гаснет плавно
            let act = s.act();
            s.fade = true;
            drop(s);
            if let Some(act) = act { quick(act); }
        }
        return;
    }
    if !visible { draw::flow(None, None, 1.0); }
    if !visible && alt && win && !mouse {
        // пустое нажатие, чтобы отпускание Win не открыло «Пуск»
        tap(&[0xE8]);
        *s = State { quick: true, awake: s.awake, drag: s.drag + 1, ring: items::quick(), ..Default::default() };
        drop(s);
                present(hwnd, PALETTE.load(Relaxed));
        place(hwnd, p);
        return;
    }
    if !mouse { s.start = None; s.skip = false; } else if s.start.is_none() { s.start = Some((p.x, p.y)); }
    if !visible {
        if mouse && alt && !s.skip && s.start.is_some_and(|(x, y)| (p.x - x).abs() + (p.y - y).abs() > 10) {
            *s = State { drag: s.drag + 1, start: s.start, awake: s.awake, ..Default::default() };
            drop(s);
                        present(hwnd, PALETTE.load(Relaxed));
            place(hwnd, p);
        }
        return;
    }
    // Alt отпущен - кольцо сразу исчезает, перетаскивание продолжается
    s.up = if !alt { 999 } else if mouse { 0 } else { s.up + (dt * 1000.0) as u32 };
    if s.up > 180 { drop(s); ShowWindow(hwnd, SW_HIDE); return; }
    // мышь зажата с Alt, а перетаскиваемого файла нет: пустое кольцо не нужно, оно прячется до отпускания кнопки
    if s.files.is_empty() { s.wait += dt; } else { s.wait = 0.0; }
    if s.wait > 0.5 { s.skip = true; s.wait = 0.0; drop(s); ShowWindow(hwnd, SW_HIDE); return; }
    s.alpha = (s.alpha + ((dt / 0.17 * 255.0) as u32).max(1)).min(255);
    follow(hwnd, &mut s);
    if let Some(act @ ("shrink" | "75" | "50" | "25" | "small" | "h264" | "hevc" | "av1" | "mb10" | "mb25" | "mb50")) = s.act() {
        let (files, drag) = (s.files.clone(), s.drag);
        let map = s.estimates.get_or_insert_default();
        if !map.contains_key(act) {
            map.insert(act, None);
            std::thread::spawn(move || {
                let value = media::estimate(&files, act);
                let mut s = state();
                if s.drag == drag { s.estimates.get_or_insert_default().insert(act, value); }
            });
        }
    }
    flow(&s, dt);
    drop(s);
    present(hwnd, PALETTE.load(Relaxed));
}

/// «Жидкое»: капля перетекает к выбранному сектору
fn flow(s: &State, dt: f32) {
    let bubble = s.open.zip(s.sub).map(|(o, i)| { let (x, y) = photo::bubble(s.mid(o) as f64, i, s.ring[o].sub.len(), 1.0); (x as f32, y as f32) });
    draw::flow(s.hover.or(s.open).map(|i| -90.0 + 360.0 / s.ring.len().max(1) as f32 * i as f32), bubble, dt);
}

/// нажать клавиши по очереди и отпустить в обратном порядке
unsafe fn tap(keys: &[u8]) {
    for &k in keys { keybd_event(k, 0, 0, 0); }
    for &k in keys.iter().rev() { keybd_event(k, 0, KEYEVENTF_KEYUP, 0); }
}

unsafe fn quick(act: &str) {
    let run = |program: &str, args: &[&str]| { let _ = std::process::Command::new(program).args(args).spawn(); };
    match act {
        "pick" => {
            // прозрачное окно на весь экран ловит клик: первый щелчок - цвет, правая кнопка - отмена
            let (x, y, w, h) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
            let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, wide("AltRingPick").as_ptr(), null(), WS_POPUP, x, y, w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null());
            SetLayeredWindowAttributes(hwnd, 0, 1, LWA_ALPHA);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
        "vol" => tap(&[0xAD]),
        "play" => tap(&[0xB3]),
        "next" => tap(&[0xB0]),
        "prev" => tap(&[0xB1]),
        "lock" => run("rundll32", &["user32.dll,LockWorkStation"]),
        "awake" => {
            let mut s = state();
            s.awake = !s.awake;
            SetThreadExecutionState(if s.awake { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
        }
        "focus" => focus_toggle(),
        "a7" => {
            if let Some(c) = pick_color() { save("accent_rgb", c as usize); save("accent", 7); refresh(); }
        }
        // тема, цвет, материал и стиль самого кольца
        a if a.len() == 2 && matches!(a.as_bytes()[0], b't' | b'a' | b'm' | b's') => {
            let n = (a.as_bytes()[1] - b'0') as usize;
            match a.as_bytes()[0] { b't' => save("theme", n), b'a' => save("accent", n), b'm' => save("material", n), _ => save("style", n) }
            refresh();
        }
        _ => {}
    }
}

unsafe extern "system" fn pick_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let mut p: POINT = zeroed();
            GetCursorPos(&mut p);
            let dc = GetDC(null_mut());
            let c = GetPixel(dc, p.x, p.y);
            ReleaseDC(null_mut(), dc);
            DestroyWindow(hwnd);
            let hex = format!("#{:02X}{:02X}{:02X}", c & 255, (c >> 8) & 255, (c >> 16) & 255);
            let _ = media::clipboard(&hex);
            card(None, hex, t("Скопировано").into(), None, false);
            0
        }
        WM_RBUTTONDOWN | WM_KEYDOWN => { DestroyWindow(hwnd); 0 }
        WM_SETCURSOR => { SetCursor(LoadCursorW(null_mut(), IDC_CROSS)); 1 }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

// ---------- мини-редактор ----------
const EDIT_OPEN: u32 = WM_APP + 3;
/// окна редакторов, ждущие перерисовки. Рисует таймер: у него самый низкий приоритет, поэтому щелчки и Esc
/// обрабатываются раньше, даже если кадр на весь экран рисуется дольше, чем приходят новые
static DIRTY: Mutex<Vec<isize>> = Mutex::new(Vec::new());
static PENDING: Mutex<Option<(PathBuf, Mode)>> = Mutex::new(None);
/// открытые редакторы по окнам: несколько окон живут одновременно
static ED: Mutex<Option<HashMap<isize, Ed>>> = Mutex::new(None);
static EDID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

fn eds() -> std::sync::MutexGuard<'static, Option<HashMap<isize, Ed>>> { ED.lock().unwrap_or_else(|e| e.into_inner()) }
fn with_ed<R>(raw: isize, f: impl FnOnce(&mut Ed) -> R) -> Option<R> { eds().as_mut()?.get_mut(&raw).map(f) }
fn redraw(hwnd: isize) {
    let mut d = DIRTY.lock().unwrap_or_else(|e| e.into_inner());
    if !d.contains(&hwnd) { d.push(hwnd); }
}
fn take_dirty(hwnd: isize) -> bool {
    let mut d = DIRTY.lock().unwrap_or_else(|e| e.into_inner());
    let n = d.len();
    d.retain(|&h| h != hwnd);
    d.len() != n
}

unsafe fn edit_draw(hwnd: HWND) {
    let Some(font) = FONT.get() else { return };
    let Some(map) = with_ed(hwnd as isize, |e| e.render(font, PALETTE.load(Relaxed), accent_rgb(), body())) else { return };
    blit(hwnd, &map, 255);
}

/// слова на фото для «Скрыть»: OCR Windows на полном снимке
fn start_ocr(raw: isize) {
    let Some((id, file)) = with_ed(raw, |e| (e.id, e.file.clone())) else { return };
    std::thread::spawn(move || {
        let found = crate::photo::open_oriented(&file).ok().map(|i| i.to_rgba8()).and_then(|img| { let (iw, ih) = (img.width() as f32, img.height() as f32); winrt::ocr(&img).ok().map(|l| (l, iw, ih)) });
        with_ed(raw, |e| if e.id == id { match found { Some((lines, iw, ih)) => e.set_words(lines, iw, ih), None => e.ocr = 3 } });
        redraw(raw);
    });
}

unsafe fn open_editor(file: PathBuf, mode: Mode) {
    let kind = media::kind(std::slice::from_ref(&file));
    let id = EDID.fetch_add(1, Relaxed);
    let mut area: RECT = zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
    let mut e = Ed::new(id, file.clone(), mode, kind);
    // страница PDF высокая: окно подгоняется под рабочую область экрана
    e.tall = ((area.bottom - area.top) as f32 - 24.0).clamp(560.0, 780.0);
    let (w, h) = (editor::W as i32, e.height() as i32);
    // новое окно чуть сдвигается, чтобы не закрывать прежние
    let shift = (eds().as_ref().map_or(0, |m| m.len()) as i32 % 6) * 28;
    let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, wide("AltRingEdit").as_ptr(), null(), WS_POPUP,
        area.left + (area.right - area.left - w) / 2 + shift, (area.top + (area.bottom - area.top - h) / 2 + shift).max(area.top), w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null());
    eds().get_or_insert_with(HashMap::new).insert(hwnd as isize, e);
    edit_draw(hwnd);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    SetTimer(hwnd, 2, 30, None);
    let raw = hwnd as isize;
    std::thread::spawn(move || {
        let alive = |f: &mut dyn FnMut(&mut Ed)| { with_ed(raw, |e| if e.id == id { f(e); true } else { false }).unwrap_or(false) };
        let load = |img: image::RgbaImage| { if let Some(p) = editor::to_pixmap(&img) { alive(&mut |e| e.set_frame(p.clone())); } redraw(raw); };
        if mode == Mode::Sign {
            let pages = pdfsign::page_count(&file).max(1);
            alive(&mut |e| e.pages = pages);
            match winrt::pdf_page(&file, 0, 1400) {
                Ok(img) => load(img),
                Err(m) => { alive(&mut |e| e.note = m.chars().take(40).collect()); redraw(raw); }
            }
            return;
        }
        if kind == 0 {
            if let Ok(img) = crate::photo::open_oriented(&file) {
                let (iw, ih) = (img.width(), img.height());
                alive(&mut |e| e.dims = (iw, ih));
                // для «Рисовать» кадр крупнее: мелкий текст нужно разглядеть при увеличении
                let side = if mode == Mode::Mark { 3000 } else { 1400 };
                load(img.thumbnail(side, side).to_rgba8());
            }
            return;
        }
        let dur = media::ffmpeg_path().and_then(|t| media::seconds(&t, &file)).unwrap_or(0.0);
        if !alive(&mut |e| { e.dur = dur; e.end = dur; if dur <= 0.0 { e.note = t("Ошибка").into(); } }) { return; }
        if kind == 1 { let n = media::audio_tracks(&file); alive(&mut |e| e.atracks = n); }
        redraw(raw);
        match (kind, mode) {
            (_, Mode::Volume) => { let peaks = media::peaks_abs(&file, 240); alive(&mut |e| e.peaks_abs = peaks.clone()); redraw(raw); }
            (2, _) => {
                let peaks = media::peaks(&file, 240);
                alive(&mut |e| e.peaks = peaks.clone());
                redraw(raw);
                if mode == Mode::Play { toggle_play(raw); }
            }
            (_, Mode::Crop) => {
                if let Some(d) = media::video_size(&file) { alive(&mut |e| e.dims = d); }
                if let Some(img) = media::frame(&file, (dur * 0.1).min(dur), 960) { load(img); }
            }
            _ => {
                if let Some(img) = media::frame(&file, 0.0, 960) { load(img); }
                if mode == Mode::Play { toggle_play(raw); }
                let n = 12;
                alive(&mut |e| e.thumbs = vec![None; n]);
                for i in 0..n {
                    let at = (i as f64 + 0.5) / n as f64 * dur;
                    if let Some(p) = media::frame(&file, at, 160).and_then(|img| editor::to_pixmap(&img)) {
                        if !alive(&mut |e| if let Some(slot) = e.thumbs.get_mut(i) { *slot = Some(p.clone()); }) { return; }
                        redraw(raw);
                    }
                }
            }
        }
    });
}

/// кадр под ручкой подгружается в фоне, всегда самый свежий запрошенный
fn kick_frame(raw: isize) {
    let job = {
        let mut g = eds();
        let Some(e) = g.as_mut().and_then(|m| m.get_mut(&raw)) else { return };
        if e.busy || e.audio || matches!(e.mode, Mode::Volume | Mode::Mark | Mode::Sign) { return; }
        let Some(at) = e.want.take() else { return };
        e.busy = true;
        (e.id, e.file.clone(), at)
    };
    std::thread::spawn(move || {
        let (id, file, mut at) = job;
        loop {
            let img = media::frame(&file, at, 960).and_then(|i| editor::to_pixmap(&i));
            let mut g = eds();
            let Some(e) = g.as_mut().and_then(|m| m.get_mut(&raw)).filter(|e| e.id == id) else { return };
            if let Some(p) = img { if !e.playing { e.set_frame(p); } }
            redraw(raw);
            match e.want.take() { Some(next) => at = next, None => { e.busy = false; return } }
        }
    });
}

/// громкость изменилась во время игры: звук продолжается с текущего места уже с новым значением
fn restart_audio(e: &mut Ed) {
    e.restart_audio = false;
    if !e.playing { return; }
    if let Some(mut c) = e.audio_child.take() { let _ = c.kill(); let _ = c.wait(); }
    let db = (e.mode == Mode::Volume).then_some(e.db);
    if let Ok(c) = media::play_audio(&e.file, e.pos, (e.play_end - e.pos).max(0.3), db, e.play_track(), e.atracks) { e.audio_child = Some(c); }
    e.audio_at = Some(std::time::Instant::now());
    if e.audio || e.mode == Mode::Volume { e.clock = Some((std::time::Instant::now(), e.pos)); }
}

fn stop_play(e: &mut Ed) {
    e.playing = false;
    e.gen += 1;
    e.clock = None;
    if let Some(mut c) = e.audio_child.take() { let _ = c.kill(); let _ = c.wait(); }
}

/// воспроизведение внутри окна: кадры из ffmpeg идут по таймеру самого потока, звук - отдельным процессом без окна
fn toggle_play(raw: isize) {
    let job = {
        let mut g = eds();
        let Some(e) = g.as_mut().and_then(|m| m.get_mut(&raw)) else { return };
        if e.playing { stop_play(e); return; }
        if e.dur <= 0.0 { return; }
        let (from, to) = if e.mode == Mode::Volume {
            // предпросмотр громкости идёт до конца записи, а не обрывается через 15 секунд
            let from = if e.pos < e.dur - 1.0 { e.pos } else { 0.0 };
            (from, e.dur)
        } else { (if e.pos >= e.start && e.pos < e.end - 0.2 { e.pos } else { e.start }, e.end) };
        e.play_end = to;
        e.gen += 1;
        e.playing = true;
        e.pos = from;
        e.note.clear();
        e.clock = Some((std::time::Instant::now(), from));
        let db = (e.mode == Mode::Volume).then_some(e.db);
        match media::play_audio(&e.file, from, to - from, db, e.play_track(), e.atracks) { Ok(c) => e.audio_child = Some(c), Err(_) => e.note = t("Нет ffplay").into() }
        (e.id, e.gen, e.file.clone(), from, to - from, e.aspect(), e.video && matches!(e.mode, Mode::Trim | Mode::Crop | Mode::Play))
    };
    let (id, gen, file, from, len, aspect, frames) = job;
    if !frames { return; }
    std::thread::spawn(move || {
        use std::io::Read;
        let (mw, mh) = (854.0f32, 480.0f32);
        let (w, h) = if aspect >= mw / mh { (mw, mw / aspect) } else { (mh * aspect, mh) };
        let (w, h) = (((w as u32) & !1).max(2), ((h as u32) & !1).max(2));
        let live = |g: &mut Option<HashMap<isize, Ed>>| -> bool { g.as_ref().and_then(|m| m.get(&raw)).is_some_and(|e| e.id == id && e.gen == gen) };
        if let Ok(mut child) = media::play_frames(&file, from, len, w, h) {
            if let Some(mut out) = child.stdout.take() {
                let mut buf = vec![0u8; (w * h * 4) as usize];
                let mut n = 0u32;
                while out.read_exact(&mut buf).is_ok() {
                    let mut g = eds();
                    if !live(&mut g) { break; }
                    if let (Some(e), Some(mut map)) = (g.as_mut().and_then(|m| m.get_mut(&raw)), tiny_skia::Pixmap::new(w, h)) {
                        map.data_mut().copy_from_slice(&buf);
                        e.frame = Some(map);
                        n += 1;
                        e.pos = from + n as f64 / 24.0;
                        // правка конца во время игры сокращает воспроизведение
                        if e.mode == Mode::Trim && e.pos >= e.end { drop(g); break; }
                    }
                    drop(g);
                    redraw(raw);
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        let mut g = eds();
        if live(&mut g) { if let Some(e) = g.as_mut().and_then(|m| m.get_mut(&raw)) { stop_play(e); } }
        drop(g);
        redraw(raw);
    });
}

/// развернуть окно редактора почти на весь экран и обратно
unsafe fn toggle_max(hwnd: HWND) {
    // на весь экран: окно закрывает монитор целиком, вместе с панелью задач
    let mut info: MONITORINFO = zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
    let (screen, area) = (info.rcMonitor, info.rcWork);
    let placed = with_ed(hwnd as isize, |e| {
        if e.big.is_some() { e.big = None; } else { e.big = Some(((screen.right - screen.left) as f32, (screen.bottom - screen.top) as f32)); }
        let (w, h) = (e.width() as i32, e.height() as i32);
        let (x, y) = if e.big.is_some() { (screen.left, screen.top) } else { (area.left + (area.right - area.left - w) / 2, (area.top + (area.bottom - area.top - h) / 2).max(area.top)) };
        (x, y, w, h)
    });
    if let Some((x, y, w, h)) = placed {
        let big = with_ed(hwnd as isize, |e| e.big.is_some()) == Some(true);
        // стиль панели задач меняется только у скрытого окна
        ShowWindow(hwnd, SW_HIDE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (WS_EX_LAYERED | if big { WS_EX_APPWINDOW } else { WS_EX_TOPMOST | WS_EX_TOOLWINDOW }) as isize);
        SetWindowPos(hwnd, if big { HWND_NOTOPMOST } else { HWND_TOPMOST }, x, y, w, h, SWP_FRAMECHANGED);
        edit_draw(hwnd);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
}

/// снимки окон для миниатюр в панели задач: окно-заместитель, ширина, высота, RGBA без прозрачности
static THUMBS: Mutex<Vec<(isize, u32, u32, Vec<u8>)>> = Mutex::new(Vec::new());

/// 32-битная картинка для DWM из RGBA
unsafe fn dib(w: u32, h: u32, rgba: &[u8]) -> HBITMAP {
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..zeroed() };
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if !bitmap.is_null() && !bits.is_null() {
        let target = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        for (to, from) in target.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) { to.copy_from_slice(&[from[2], from[1], from[0], 255]); }
    }
    bitmap
}

/// свернуть: окно прячется, а в панели задач появляется отдельная кнопка с значком программы и миниатюрой окна
unsafe fn minimize_editor(hwnd: HWND) {
    let Some(font) = FONT.get() else { return };
    let Some((title, shot)) = with_ed(hwnd as isize, |e| {
        stop_play(e);
        (format!("AltRing · {}", e.file.file_name().unwrap_or_default().to_string_lossy()), e.render(font, PALETTE.load(Relaxed), accent_rgb(), body()))
    }) else { return };
    // снимок окна поверх тёмной подложки (у окна скруглённые прозрачные углы)
    let (sw, sh) = (shot.width(), shot.height());
    let mut rgba = Vec::with_capacity((sw * sh * 4) as usize);
    for px in shot.pixels() {
        let c = px.demultiply();
        let a = c.alpha() as u32;
        for (v, bg) in [(c.red(), 22u32), (c.green(), 24), (c.blue(), 30)] { rgba.push(((v as u32 * a + bg * (255 - a)) / 255) as u8); }
        rgba.push(255);
    }
    ShowWindow(hwnd, SW_HIDE);
    let proxy = CreateWindowExW(WS_EX_APPWINDOW, wide("AltRingTask").as_ptr(), wide(&title).as_ptr(), WS_OVERLAPPEDWINDOW,
        CW_USEDEFAULT, CW_USEDEFAULT, 360, 120, null_mut(), null_mut(), GetModuleHandleW(null()), null());
    SetWindowLongPtrW(proxy, GWLP_USERDATA, hwnd as isize);
    THUMBS.lock().unwrap_or_else(|e| e.into_inner()).push((proxy as isize, sw, sh, rgba));
    // миниатюру и просмотр рисуем сами, иначе панель задач показывает пустую серую плашку
    let on: i32 = 1;
    for attr in [7, 10] { windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(proxy, attr, (&on as *const i32).cast(), 4); }
    ShowWindow(proxy, SW_SHOWMINNOACTIVE);
}

/// кнопка в панели задач: щелчок возвращает окно редактора (оно снова поверх всех), закрытие отменяет работу
unsafe extern "system" fn task_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let editor_hwnd = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as HWND;
    let restore = |hwnd: HWND| {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        DestroyWindow(hwnd);
        if !editor_hwnd.is_null() && IsWindow(editor_hwnd) != 0 {
            ShowWindow(editor_hwnd, SW_SHOW);
            SetForegroundWindow(editor_hwnd);
            edit_draw(editor_hwnd);
        }
    };
    match msg {
        // WM_DWMSENDICONICTHUMBNAIL: миниатюра над кнопкой в панели задач; в lParam старшее слово - наибольшая ширина, младшее - высота
        0x0323 => {
            let (mw, mh) = (((l >> 16) & 0xFFFF) as u32, (l & 0xFFFF) as u32);
            let shot = THUMBS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|t| t.0 == hwnd as isize).map(|t| (t.1, t.2, t.3.clone()));
            if let (Some((sw, sh, rgba)), true) = (shot, mw > 0 && mh > 0) {
                let k = (mw as f32 / sw as f32).min(mh as f32 / sh as f32).min(1.0);
                let (tw, th) = (((sw as f32 * k) as u32).max(1), ((sh as f32 * k) as u32).max(1));
                if let Some(img) = image::RgbaImage::from_raw(sw, sh, rgba) {
                    let small = image::imageops::thumbnail(&img, tw, th);
                    let bitmap = dib(tw, th, small.as_raw());
                    windows_sys::Win32::Graphics::Dwm::DwmSetIconicThumbnail(hwnd, bitmap, 0);
                    DeleteObject(bitmap as _);
                }
            }
            0
        }
        // WM_DWMSENDICONICLIVEPREVIEWBITMAP: просмотр окна при наведении на миниатюру
        0x0326 => {
            let shot = THUMBS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|t| t.0 == hwnd as isize).map(|t| (t.1, t.2, t.3.clone()));
            if let Some((sw, sh, rgba)) = shot {
                let bitmap = dib(sw, sh, &rgba);
                windows_sys::Win32::Graphics::Dwm::DwmSetIconicLivePreviewBitmap(hwnd, bitmap, null(), 0);
                DeleteObject(bitmap as _);
            }
            0
        }
        WM_DESTROY => { THUMBS.lock().unwrap_or_else(|e| e.into_inner()).retain(|t| t.0 != hwnd as isize); DefWindowProcW(hwnd, msg, w, l) }
        WM_SYSCOMMAND if (w & 0xFFF0) == SC_RESTORE as usize => { restore(hwnd); 0 }
        WM_SIZE if w as u32 == SIZE_RESTORED || w as u32 == SIZE_MAXIMIZED => { restore(hwnd); 0 }
        WM_CLOSE => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            DestroyWindow(hwnd);
            if !editor_hwnd.is_null() && IsWindow(editor_hwnd) != 0 { DestroyWindow(editor_hwnd); }
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

/// готовый результат редактора отправляется туда, куда выбрано
fn deliver(id: u32, to: editor::Save, file: &std::path::Path, out: PathBuf, name: String) {
    let (title, out) = match to {
        editor::Save::Copy => { desktop::settle(file, std::slice::from_ref(&out)); ("Готово", out) }
        editor::Save::Replace => swap(file, &out),
        editor::Save::Clip => {
            // результат не остаётся рядом с исходным: он переезжает во временную папку и кладётся в буфер
            let dir = std::env::temp_dir().join("AltRing").join(format!("clip{id}_{}", now_secs()));
            let kept = dir.join(file.with_extension(out.extension().unwrap_or_default()).file_name().unwrap_or_default());
            let moved = std::fs::create_dir_all(&dir).is_ok() && (std::fs::rename(&out, &kept).is_ok() || std::fs::copy(&out, &kept).is_ok_and(|_| std::fs::remove_file(&out).is_ok()));
            let result = if moved { kept } else { out };
            (if unsafe { copy_to_clipboard(&result) } { "В буфере обмена" } else { "Буфер обмена занят" }, result)
        }
    };
    card(Some(id), t(title).into(), name, Some(out), false);
}

/// замена исходного результатом; прежний файл - в корзину
fn swap(file: &std::path::Path, out: &std::path::Path) -> (&'static str, PathBuf) {
    let at = desktop::position(file);
    let (now, recycled) = media::replace(file, out, |f| unsafe { recycle(f) });
    if let Some(at) = at { desktop::put(&now, at); }
    (if recycled { "Готово" } else { "Прежний файл оставлен" }, now)
}

unsafe fn recycle(file: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let from: Vec<u16> = file.as_os_str().encode_wide().chain([0, 0]).collect();
    // файл может ещё держать проигрыватель, поэтому несколько попыток
    for _ in 0..4 {
        let mut op: SHFILEOPSTRUCTW = zeroed();
        op.wFunc = FO_DELETE;
        op.pFrom = from.as_ptr();
        // там, где корзины нет (сетевой диск), Windows переспросит, прежде чем удалить насовсем
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_WANTNUKEWARNING) as u16;
        if SHFileOperationW(&mut op) == 0 { return op.fAnyOperationsAborted == 0 && !file.exists(); }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    false
}

/// в буфер кладётся файл (вставляется в папку или чат), а у картинки ещё и само изображение
unsafe fn copy_to_clipboard(file: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    let global = |bytes: &[u8]| {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if !h.is_null() {
            let p = GlobalLock(h) as *mut u8;
            if !p.is_null() { std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len()); GlobalUnlock(h); }
        }
        h
    };
    // DROPFILES: смещение списка 20 байт, точка и флаги нулевые, в конце признак UTF-16
    let mut drop: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    drop.extend(file.as_os_str().encode_wide().chain([0, 0]).flat_map(u16::to_le_bytes));
    let picture = (media::kind(&[file.to_path_buf()]) == 0).then(|| image::open(file).ok()).flatten().map(|i| {
        let img = i.to_rgba8();
        let mut dib: Vec<u8> = Vec::with_capacity(40 + img.len());
        for v in [40u32, img.width(), img.height(), 1 | (32 << 16), 0, 0, 0, 0, 0, 0] { dib.extend(v.to_le_bytes()); }
        // строки снизу вверх, порядок BGRA
        for row in img.rows().rev() { for p in row { dib.extend([p[2], p[1], p[0], p[3]]); } }
        dib
    });
    if OpenClipboard(MAIN.load(Relaxed) as HWND) == 0 { return false; }
    EmptyClipboard();
    let mut ok = !SetClipboardData(15 /* CF_HDROP */, global(&drop) as _).is_null();
    if let Some(dib) = picture { ok |= !SetClipboardData(8 /* CF_DIB */, global(&dib) as _).is_null(); }
    CloseClipboard();
    ok
}

unsafe fn editor_cmd(hwnd: HWND, cmd: Cmd) {
    match cmd {
        Cmd::Close => { DestroyWindow(hwnd); }
        Cmd::Play => toggle_play(hwnd as isize),
        Cmd::Maximize => toggle_max(hwnd),
        Cmd::Minimize => minimize_editor(hwnd),
        Cmd::Save(to) => {
            let Some(mut e) = eds().as_mut().and_then(|m| m.remove(&(hwnd as isize))) else { return };
            stop_play(&mut e);
            DestroyWindow(hwnd);
            let (file, mode, range, rect, db, marks, rot, fstyle, track) = (e.file.clone(), e.mode, (e.start, e.end), e.crop, e.db, std::mem::take(&mut e.marks), e.rot, e.fstyle, e.keep_track());
            std::thread::spawn(move || {
                let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let id = card(None, t("Обработка").into(), name.clone(), None, true);
                media::JOB.with(|j| j.set(id));
                let result = match mode {
                    Mode::Trim => media::cut(&file, range.0, range.1, track),
                    Mode::Crop => media::crop(&file, rect, rot, track),
                    Mode::Volume => media::volume(&file, db),
                    Mode::Mark => media::mark(&file, &marks),
                    Mode::Sign => media::sign(&file, &marks),
                    Mode::Play => return,
                };
                // выбранная рамка ложится на готовый результат, промежуточный файл не остаётся
                let result = match (result, fstyle, mode) {
                    (Ok(out), Some(style), Mode::Crop | Mode::Mark) => media::framed(&out, style).inspect(|_| { let _ = std::fs::remove_file(&out); }),
                    (r, _, _) => r,
                };
                media::finish(id);
                match result {
                    Ok(out) => deliver(id, to, &file, out, name),
                    Err(e) => { card(Some(id), e.to_string().chars().take(36).collect(), name, Some(file), false); }
                }
            });
        }
    }
}

unsafe extern "system" fn edit_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = ((l as i16) as f32, ((l >> 16) as i16) as f32);
    // любое действие на шкале останавливает воспроизведение
    let touch = |f: &mut dyn FnMut(&mut Ed) -> Option<Cmd>| -> Option<Cmd> {
        let mut g = eds();
        let e = g.as_mut()?.get_mut(&(hwnd as isize))?;
        let c = f(e);
        if e.stop_req { e.stop_req = false; if e.playing { stop_play(e); } }
        if e.restart_audio && e.audio_at.is_none_or(|t| t.elapsed().as_millis() > 220) { restart_audio(e); }
        c
    };
    let cmd = match msg {
        WM_NCHITTEST => {
            let mut r: RECT = zeroed();
            GetWindowRect(hwnd, &mut r);
            let (px, py) = ((l as i16) as i32 - r.left, ((l >> 16) as i16) as i32 - r.top);
            return if with_ed(hwnd as isize, |e| e.caption(px as f32, py as f32)).unwrap_or(false) { HTCAPTION as LRESULT } else { HTCLIENT as LRESULT };
        }
        WM_LBUTTONDOWN => {
            SetCapture(hwnd);
            let c = touch(&mut |e| e.down(x, y));
            // «Скрыть»: слова ищутся в отдельном потоке
            if with_ed(hwnd as isize, |e| std::mem::take(&mut e.want_ocr)) == Some(true) { start_ocr(hwnd as isize); }
            c
        }
        WM_MOUSEMOVE if w & 0x11 != 0 => { touch(&mut |e| { e.moved(x, y); None }) }
        // колесо: с Ctrl масштаб (координаты колеса - экранные), без него прокрутка увеличенного кадра
        WM_MOUSEWHEEL => {
            let mut r: RECT = zeroed();
            GetWindowRect(hwnd, &mut r);
            let (px, py) = ((((l as i16) as i32) - r.left) as f32, ((((l >> 16) as i16) as i32) - r.top) as f32);
            let (ctrl, shift) = (GetKeyState(VK_CONTROL as i32) < 0, GetKeyState(VK_SHIFT as i32) < 0);
            let delta = ((w >> 16) as i16) as i32;
            touch(&mut |e| { e.wheel(px, py, delta, ctrl, shift); None })
        }
        WM_MBUTTONDOWN => { SetCapture(hwnd); touch(&mut |e| { e.pan_start(x, y); None }) }
        WM_MBUTTONUP => { ReleaseCapture(); touch(&mut |e| { e.up(); None }) }
        WM_LBUTTONUP => {
            ReleaseCapture();
            let mut again = false;
            let c = touch(&mut |e| { e.up(); if e.restart_audio { restart_audio(e); } if e.resume { e.resume = false; again = true; } None });
            if again { toggle_play(hwnd as isize); }
            c
        }
        WM_KEYDOWN => {
            let (shift, ctrl) = (GetKeyState(VK_SHIFT as i32) < 0, GetKeyState(VK_CONTROL as i32) < 0);
            touch(&mut |e| e.key(w as u16, shift, ctrl))
        }
        // набор надписи в «Рисовать»
        WM_CHAR => { if let Some(c) = char::from_u32(w as u32) { touch(&mut |e| { e.typed(c); None }); } None }
        WM_TIMER => {
            // кадры видео приходят сами; по таймеру идёт только линия у звука
            let mut redraw_now = take_dirty(hwnd as isize);
            // другая страница PDF подгружается в фоне; если пользователь успел перелистнуть ещё раз, старый результат отбрасывается
            let page = with_ed(hwnd as isize, |e| e.reload.take().map(|p| (e.id, e.file.clone(), p))).flatten();
            if let Some((id, file, pg)) = page {
                let raw = hwnd as isize;
                std::thread::spawn(move || {
                    let img = winrt::pdf_page(&file, pg as u32, 1400);
                    let mut g = eds();
                    if let Some(e) = g.as_mut().and_then(|m| m.get_mut(&raw)).filter(|e| e.id == id && e.page == pg) {
                        match img { Ok(img) => { if let Some(p) = editor::to_pixmap(&img) { e.set_frame(p); } } Err(m) => e.note = m.chars().take(40).collect() }
                    }
                    drop(g);
                    redraw(raw);
                });
            }
            if with_ed(hwnd as isize, |e| e.animating()) == Some(true) { redraw_now = true; }
            with_ed(hwnd as isize, |e| {
                if e.playing && (e.audio || e.mode == Mode::Volume) {
                    let finished = e.audio_child.as_mut().map_or(true, |c| c.try_wait().map_or(true, |s| s.is_some()));
                    match e.clock { Some((t0, from)) if !finished && from + t0.elapsed().as_secs_f64() < (if e.mode == Mode::Volume { e.play_end } else { e.end }) => e.pos = from + t0.elapsed().as_secs_f64(), _ => stop_play(e) }
                    redraw_now = true;
                }
            });
            if !redraw_now { return 0; }
            None
        }
        WM_DESTROY => {
            if let Some(mut e) = eds().as_mut().and_then(|m| m.remove(&(hwnd as isize))) { stop_play(&mut e); }
            return DefWindowProcW(hwnd, msg, w, l);
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    };
    if let Some(cmd) = cmd { editor_cmd(hwnd, cmd); if cmd != Cmd::Play { return 0; } }
    kick_frame(hwnd as isize);
    edit_draw(hwnd);
    0
}

unsafe extern "system" fn plain_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(hwnd, msg, w, l) }

unsafe fn pick_color() -> Option<u32> {
    let mut custom = [0u32; 16];
    let mut cc: windows_sys::Win32::UI::Controls::Dialogs::CHOOSECOLORW = zeroed();
    cc.lStructSize = std::mem::size_of_val(&cc) as u32;
    cc.hwndOwner = GetForegroundWindow();
    cc.rgbResult = crate::icons::CUSTOM.load(Relaxed);
    cc.lpCustColors = custom.as_mut_ptr();
    cc.Flags = windows_sys::Win32::UI::Controls::Dialogs::CC_RGBINIT | windows_sys::Win32::UI::Controls::Dialogs::CC_FULLOPEN | windows_sys::Win32::UI::Controls::Dialogs::CC_ANYCOLOR;
    (windows_sys::Win32::UI::Controls::Dialogs::ChooseColorW(&mut cc) != 0).then_some(cc.rgbResult)
}

// ---------- фокус: всё затемнено, кроме активного окна ----------
static FOCUS: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static FRECT: [std::sync::atomic::AtomicI32; 4] = [const { std::sync::atomic::AtomicI32::new(i32::MIN) }; 4];

unsafe fn focus_toggle() {
    let old = FOCUS.swap(0, Relaxed);
    if old != 0 { DestroyWindow(old as HWND); return; }
    let (x, y, w, h) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
    let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE, wide("AltRingFocus").as_ptr(), null(), WS_POPUP,
        x, y, w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null());
    SetLayeredWindowAttributes(hwnd, 0, 170, LWA_ALPHA);
    for r in &FRECT { r.store(i32::MIN, Relaxed); }
    FOCUS.store(hwnd as isize, Relaxed);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    focus_update();
}

/// вырез в затемнении следует за активным окном; чужие окна программы (кольцо, редактор) не считаются
unsafe fn focus_update() {
    let f = FOCUS.load(Relaxed);
    if f == 0 { return; }
    let hwnd = f as HWND;
    let fg = GetForegroundWindow();
    if fg.is_null() || fg == hwnd { return; }
    let mut pid = 0u32;
    GetWindowThreadProcessId(fg, &mut pid);
    if pid == std::process::id() { return; }
    if fg == GetShellWindow() || fg == GetDesktopWindow() || IsIconic(fg) != 0 || IsWindowVisible(fg) == 0 {
        ShowWindow(hwnd, SW_HIDE);
        FRECT[0].store(i32::MIN, Relaxed);
        return;
    }
    let (mut r, mut o): (RECT, RECT) = (zeroed(), zeroed());
    GetWindowRect(fg, &mut r);
    GetWindowRect(hwnd, &mut o);
    let hole = [r.left - o.left, r.top - o.top, r.right - o.left, r.bottom - o.top];
    if IsWindowVisible(hwnd) == 0 { ShowWindow(hwnd, SW_SHOWNOACTIVATE); FRECT[0].store(i32::MIN, Relaxed); }
    if (0..4).all(|i| FRECT[i].load(Relaxed) == hole[i]) { return; }
    for i in 0..4 { FRECT[i].store(hole[i], Relaxed); }
    let full = CreateRectRgn(0, 0, o.right - o.left, o.bottom - o.top);
    let cut = CreateRectRgn(hole[0], hole[1], hole[2], hole[3]);
    CombineRgn(full, full, cut, RGN_DIFF);
    DeleteObject(cut);
    SetWindowRgn(hwnd, full, 1);
}

unsafe fn pick_folder() -> Option<PathBuf> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let mut info: BROWSEINFOW = zeroed();
    info.ulFlags = BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS;
    let list = SHBrowseForFolderW(&info);
    let mut buf = [0u16; 260];
    (!list.is_null() && SHGetPathFromIDListW(list, buf.as_mut_ptr()) != 0)
        .then(|| PathBuf::from(String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(0)])))
}

/// что показать в уведомлении: заголовок, строка, файл для «открыть»
struct Card { id: u32, title: String, line: String, file: Option<PathBuf>, busy: bool, left: u32, ask: bool, eta: Option<media::Eta> }
/// предложенное обновление и главное окно (для выхода при установке)
static OFFER: Mutex<Option<update::Release>> = Mutex::new(None);
static MAIN: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static CARDS: Mutex<Vec<Card>> = Mutex::new(Vec::new());
static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
static TOAST: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
fn cards() -> std::sync::MutexGuard<'static, Vec<Card>> { CARDS.lock().unwrap_or_else(|e| e.into_inner()) }

/// создаёт или обновляет карточку; законченная сопровождается звуком уведомления
fn card(id: Option<u32>, title: String, line: String, file: Option<PathBuf>, busy: bool) -> u32 {
    let id = id.unwrap_or_else(|| NEXT.fetch_add(1, Relaxed));
    let new = Card { id, title, line, file, busy, left: if busy { 117 } else { 83 }, ask: false, eta: None };
    let mut list = cards();
    match list.iter_mut().find(|c| c.id == id) { Some(c) => *c = new, None => list.push(new) }
    // звук вшит в программу; SND_MEMORY читает его прямо из exe
    if !busy {
        static SOUND: &[u8] = include_bytes!("../assets/notify.wav");
        unsafe { windows_sys::Win32::Media::Audio::PlaySoundW(SOUND.as_ptr().cast(), null_mut(), windows_sys::Win32::Media::Audio::SND_MEMORY | windows_sys::Win32::Media::Audio::SND_ASYNC | windows_sys::Win32::Media::Audio::SND_NODEFAULT); }
    }
    id
}

/// карточка-вопрос с кнопками «Да», «Нет» и «…»; висит, пока на неё не ответят
fn ask_card(title: String, line: String) {
    let id = NEXT.fetch_add(1, Relaxed);
    let mut list = cards();
    list.retain(|c| !c.ask);
    list.push(Card { id, title, line, file: None, busy: false, left: 117, ask: true, eta: None });
    drop(list);
    static SOUND: &[u8] = include_bytes!("../assets/notify.wav");
    unsafe { windows_sys::Win32::Media::Audio::PlaySoundW(SOUND.as_ptr().cast(), null_mut(), windows_sys::Win32::Media::Audio::SND_MEMORY | windows_sys::Win32::Media::Audio::SND_ASYNC | windows_sys::Win32::Media::Audio::SND_NODEFAULT); }
}

fn now_secs() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
fn skipped_tag() -> String { std::fs::read_to_string(media::data_dir().join("update_skip")).unwrap_or_default().trim().to_string() }

/// автоматическая проверка в фоне: молчит, если сети нет, версия та же или это предложение уже отклонено
fn check_updates() {
    std::thread::spawn(move || {
        let current = env!("CARGO_PKG_VERSION");
        match update::check(current, setting("beta") != 0) {
            update::Check::Newer(r) => {
                if skipped_tag() == r.tag { return; }
                let title = format!("{} {}", t("Обновление"), r.tag);
                *OFFER.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                ask_card(title, t("Установить сейчас?").into());
            }
            _ => {}
        }
    });
}

/// автопроверка при запуске (через 20 секунд, чтобы не мешать загрузке); «напомнить позже» откладывает её на 1-5 часов
fn schedule_update_check(delay: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(delay));
        if setting("update_off") != 0 { return; }
        let until = setting("update_snooze") as u64;
        if until > now_secs() { schedule_update_check(until - now_secs()); return; }
        check_updates();
    });
}

/// «Да»: скачать новый exe, подменить текущий и запустить заново
fn install_update() {
    let Some(r) = OFFER.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    std::thread::spawn(move || {
        if r.url.is_empty() {
            let _ = std::process::Command::new("explorer").arg(format!("https://github.com/{}/releases/latest", update::REPO)).spawn();
            return;
        }
        let line = format!("AltRing {}", r.tag);
        let id = card(None, t("Загрузка обновления").into(), line.clone(), None, true);
        let dir = std::env::temp_dir().join("AltRing");
        let _ = std::fs::create_dir_all(&dir);
        let dest = dir.join("AltRing_new.exe");
        if update::download(&r.url, &dest) && update::apply(&dest) {
            unsafe { Shell_NotifyIconW(NIM_DELETE, &tray_data(MAIN.load(Relaxed) as HWND)); }
            std::process::exit(0);
        }
        card(Some(id), t("Не удалось скачать").into(), line, None, false);
    });
}

/// кнопка «…» у вопроса об обновлении
unsafe fn ask_more(hwnd: HWND) {
    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING, 1, wide(t("Напомнить позже")).as_ptr());
    AppendMenuW(menu, MF_STRING, 2, wide(t("Не напоминать")).as_ptr());
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let choice = TrackPopupMenu(menu, TPM_RETURNCMD, p.x, p.y, 0, hwnd, null()) as usize;
    DestroyMenu(menu);
    match choice {
        1 => {
            // через 1-5 часов, по ходу часов: случайность не нужна, нужен разброс
            let hours = 1 + now_secs() % 5;
            save("update_snooze", (now_secs() + hours * 3600) as usize);
            schedule_update_check(hours * 3600);
        }
        2 => save("update_off", 1),
        _ => return,
    }
    cards().retain(|c| !c.ask);
}

/// карточки складываются стопкой; пока курсор на карточке, её отсчёт начинается заново
unsafe fn toast_tick() {
    let (hwnd, Some(font)) = (TOAST.load(Relaxed) as HWND, FONT.get()) else { return };
    let (mut list, mut p, mut r): (_, POINT, RECT) = (cards(), zeroed(), zeroed());
    GetCursorPos(&mut p);
    GetWindowRect(hwnd, &mut r);
    let over = (PtInRect(&r, p) != 0).then(|| ((p.y - r.top) / draw::CARD as i32) as usize);
    for (i, c) in list.iter_mut().enumerate() {
        // карточка долгой работы висит, пока идёт работа
        if over == Some(i) || c.ask || (c.busy && media::progress(c.id).is_some()) { c.left = if c.busy { 117 } else { 83 } } else { c.left = c.left.saturating_sub(1) }
    }
    list.retain(|c| c.left > 0);
    if list.is_empty() { drop(list); ShowWindow(hwnd, SW_HIDE); return; }
    let now = std::time::Instant::now();
    let view: Vec<_> = list.iter_mut().map(|c| {
        let buttons = if c.ask { vec![t("Да").to_string(), t("Нет").to_string(), "…".to_string()] } else { Vec::new() };
        match c.busy.then(|| media::progress(c.id)).flatten() {
            Some((done, left)) => {
                // оставшееся время не прыгает: см. media::Eta
                let eta = c.eta.get_or_insert_with(|| media::Eta::new(left, now)).show(left, now);
                (format!("{}% · {} {}", (done * 100.0) as u32, t("осталось"), editor::clock(eta).split('.').next().unwrap_or("")), c.line.clone(), true, Some(done), buttons)
            }
            None => (c.title.clone(), c.line.clone(), c.busy, None, buttons),
        }
    }).collect();
    drop(list);
    let phase = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f32 / 180.0);
    let mut area: RECT = zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
    let map = draw::toasts(font, &view, PALETTE.load(Relaxed), accent_rgb(), phase);
    blit(hwnd, &map, 215);
    SetWindowPos(hwnd, HWND_TOPMOST, area.right - 332, area.bottom - 12 - map.height() as i32, 320, map.height() as i32, SWP_NOACTIVATE | SWP_SHOWWINDOW);
}

unsafe extern "system" fn toast_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg != WM_LBUTTONUP { return DefWindowProcW(hwnd, msg, w, l); }
    let (x, y) = (l as u16 as i32, (l >> 16) as u16 as i32);
    let mut list = cards();
    let i = (y / draw::CARD as i32) as usize;
    if i >= list.len() { return 0; }
    let local = y % (draw::CARD as i32);
    let cross = x > 284 && local < 36;
    if list[i].ask && !cross {
        // вопрос закрывается только своими кнопками
        let k = draw::TOAST_BTN.iter().position(|&(bx, bw)| (58..88).contains(&local) && x as f32 >= bx && x as f32 <= bx + bw);
        drop(list);
        match k {
            Some(0) => { cards().retain(|c| !c.ask); install_update(); }
            Some(1) => {
                if let Some(r) = OFFER.lock().unwrap_or_else(|e| e.into_inner()).take() { let _ = std::fs::create_dir_all(media::data_dir()); let _ = std::fs::write(media::data_dir().join("update_skip"), r.tag); }
                cards().retain(|c| !c.ask);
            }
            Some(_) => ask_more(hwnd),
            None => {}
        }
        return 0;
    }
    let c = list.remove(i);
    if !cross {
        if let Some(f) = c.file { let _ = std::process::Command::new("explorer").arg(format!("/select,{}", f.display())).spawn(); }
    }
    0
}

/// картинка поверх всех окон: тащить мышью, закрыть двойным или правым щелчком
unsafe extern "system" fn pin_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => HTCAPTION as LRESULT,
        WM_NCLBUTTONDBLCLK | WM_NCRBUTTONUP => { DestroyWindow(hwnd); 0 }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

unsafe fn pin(file: &std::path::Path) {
    let Ok(img) = image::open(file) else { return };
    let img = img.thumbnail(420, 420).to_rgba8();
    let Some(mut map) = tiny_skia::Pixmap::new(img.width(), img.height()) else { return };
    for (to, from) in map.pixels_mut().iter_mut().zip(img.pixels()) { *to = tiny_skia::ColorU8::from_rgba(from[0], from[1], from[2], from[3].max(1)).premultiply(); }
    let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, wide("AltRingPin").as_ptr(), null(), WS_POPUP,
        200, 200, img.width() as i32, img.height() as i32, null_mut(), null_mut(), GetModuleHandleW(null()), null());
    blit(hwnd, &map, 255);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
}

fn listing(dir: &std::path::Path) -> Vec<PathBuf> { std::fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default() }

fn start(files: Vec<PathBuf>, act: &'static str) {
    if act == "modinstall" {
        // вопрос задаётся из своего потока, чтобы не держать Проводник, откуда тянули файл
        std::thread::spawn(move || for f in files {
            if let Ok(source) = std::fs::read_to_string(&f) { install_module(&f.file_name().unwrap_or_default().to_string_lossy(), &source); }
        });
        return;
    }
    if let Some((module, button)) = modules::button(act) {
        if button.window.is_empty() { run_module(module, button, files, Vec::new()); }
        else {
            let values = button.window.iter().map(|c| c.value).collect();
            let listen = files.first().filter(|_| !button.preview.is_empty()).map(|f| Listen::new(f));
            unsafe { open_panel(Panel::Form { module, button, files, values, grab: None, listen }); }
        }
        return;
    }
    let name = files.first().and_then(|f| f.file_name()).unwrap_or_default().to_string_lossy().into_owned();
    // (закончено, номер карточки): «Обработка» появляется, только если работа длится дольше 2 секунд
    let shared = std::sync::Arc::new(Mutex::new((false, None::<u32>)));
    // номер карточки известен заранее: по нему работа сообщает, сколько уже сделано
    let job = NEXT.fetch_add(1, Relaxed);
    if matches!(media::kind(&files), 1 | 2 | 4) || matches!(act, "bg" | "clean") {
        let (shared, name) = (shared.clone(), name.clone());
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let mut g = shared.lock().unwrap_or_else(|e| e.into_inner());
            if !g.0 { g.1 = Some(card(Some(job), t("Обработка").into(), name, None, true)); }
        });
    }
    std::thread::spawn(move || {
        media::JOB.with(|j| j.set(job));
        let folder = if matches!(act, "copyto" | "move") { unsafe { pick_folder() } } else { None };
        if matches!(act, "copyto" | "move") && folder.is_none() { return; }
        let clock = std::time::Instant::now();
        // что лежало на рабочем столе до работы: новые файлы потом встанут рядом с исходным
        let desk = files.first().and_then(|f| f.parent()).filter(|p| desktop::is_desktop(p)).map(|p| (p.to_path_buf(), listing(p)));
        let kind = media::kind(&files);
        let replacing = setting("replace") != 0 && media::replaces(act, kind);
        let mut kept_copy = false;
        let errors = if replacing {
            // по одному файлу: у каждого результата свой исходный
            files.iter().flat_map(|f| {
                photo::take_out();
                let errors = media::run(std::slice::from_ref(f), act, None);
                if let (true, Some(out)) = (errors.is_empty(), photo::take_out()) { kept_copy |= out.exists() && swap(f, &out).0 != "Готово"; }
                errors
            }).collect()
        } else { media::run(&files, act, folder.as_deref()) };
        media::finish(job);
        if let (Some((dir, before)), Some(origin)) = (desk, files.first()) {
            let new: Vec<PathBuf> = listing(&dir).into_iter().filter(|p| !before.contains(p)).collect();
            desktop::settle(origin, &new);
        }
        let id = { let mut g = shared.lock().unwrap_or_else(|e| e.into_inner()); g.0 = true; g.1 };
        let first = files.first().cloned();
        if let Some((file, message)) = errors.first() {
            // причина - в заголовке, чтобы длинное имя её не скрывало
            card(id, message.chars().take(36).collect(), if file.is_empty() { name } else { file.clone() }, first, false);
            let log: Vec<String> = errors.iter().map(|(f, m)| format!("{f}: {m}")).collect();
            let _ = std::fs::write(std::env::temp_dir().join("AltRing-errors.log"), log.join("\r\n"));
        } else if kept_copy {
            card(id, t("Прежний файл оставлен").into(), name, first, false);
        } else if id.is_some() || (clock.elapsed().as_secs() >= 4 && matches!(media::kind(&files), 0 | 3 | 5)) {
            card(id, t("Готово").into(), name, first, false);
        }
    });
}

unsafe fn paths(data: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    let Ok(mut medium) = data.GetData(&format) else { return Vec::new() };
    let drop = medium.u.hGlobal.0 as HDROP;
    let files = (0..DragQueryFileW(drop, u32::MAX, null_mut(), 0)).map(|i| {
        let mut buf = vec![0u16; DragQueryFileW(drop, i, null_mut(), 0) as usize + 1];
        let n = DragQueryFileW(drop, i, buf.as_mut_ptr(), buf.len() as u32) as usize;
        PathBuf::from(String::from_utf16_lossy(&buf[..n]))
    }).collect();
    ReleaseStgMedium(&mut medium);
    files
}
unsafe fn gpu() -> Option<usize> {
    let mut found = Vec::new();
    for i in 0.. {
        let mut d: DISPLAY_DEVICEW = zeroed();
        d.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        if EnumDisplayDevicesW(null(), i, &mut d, 0) == 0 { break; }
        let id = String::from_utf16_lossy(&d.DeviceID);
        found.extend(media::VENDORS.iter().position(|v| id.contains(v.0)));
    }
    // отдельная карта важнее встроенной
    found.into_iter().min()
}

#[implement(IDropTarget)]
struct Target(HWND);

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Option<&IDataObject>, k: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows_core::Result<()> {
        let files = data.map(|d| unsafe { paths(d) }).unwrap_or_default();
        {
            let mut s = state();
            if s.files != files {
                let kind = media::kind(&files);
                s.drag += 1;
                s.estimates = None;
                s.dims = match files.as_slice() { [f] if kind == 0 => image::image_dimensions(f).ok(), _ => None };
                let exts: Vec<String> = files.iter().map(|f| match f.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str() { "jpeg" => "jpg".into(), e => e.to_string() }).collect();
                let ext = if exts.windows(2).all(|w| w[0] == w[1]) { exts.first().cloned().unwrap_or_default() } else { String::new() };
                let undo = files.first().is_some_and(|f| media::has_undo(f));
                s.ring = if files.is_empty() { Vec::new() } else { items::ring(kind, &CODECS.lock().unwrap_or_else(|e| e.into_inner()), &ext, undo, files.len()) };
                if !files.is_empty() {
                    let installed = modules::all();
                    modules::apply(&mut s.ring, kind, &installed);
                    if files.iter().all(|f| modules::looks_like(f)) { s.ring.insert(0, Item { label: t("Установить модуль").into(), act: "modinstall", sub: Vec::new() }); }
                    MOD_ACCENT.store(modules::accent(&installed).map_or(0, |(r, g, b)| 1 << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32), Relaxed);
                }
                s.files = files;
            }
        }
        self.DragOver(k, pt, effect)
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> windows_core::Result<()> {
        // без действия - DROPEFFECT_NONE: отпускание кнопки отменяет перенос, ярлык не создаётся
        unsafe {
            let mut s = state();
            follow(self.0, &mut s);
            *effect = if s.act().is_some() { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
        }
        Ok(())
    }
    fn DragLeave(&self) -> windows_core::Result<()> { Ok(()) }
    fn Drop(&self, _: Option<&IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> windows_core::Result<()> {
        unsafe {
            let mut s = state();
            follow(self.0, &mut s);
            *effect = DROPEFFECT_NONE;
            if let Some(act) = s.act() {
                *effect = if act == "move" { DROPEFFECT_NONE } else { DROPEFFECT_COPY };
                // окна «поверх» создаются в главном потоке
                if act == "float" { for f in &s.files { pin(f); } }
                else if matches!(act, "trim" | "crop" | "vol_ed" | "mark" | "player" | "sign") {
                    // редактор открывается уже после завершения переноса
                    if let Some(f) = s.files.first() { *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some((f.clone(), match act { "trim" => Mode::Trim, "crop" => Mode::Crop, "vol_ed" => Mode::Volume, "player" => Mode::Play, "sign" => Mode::Sign, _ => Mode::Mark })); PostMessageW(self.0, EDIT_OPEN, 0, 0); }
                } else { start(s.files.clone(), act); }
            }
            drop(s);
            ShowWindow(self.0, SW_HIDE);
        }
        Ok(())
    }
}

fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { zeroed() };
    d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = 1;
    d
}
unsafe fn add_tray(hwnd: HWND) {
    let mut d = tray_data(hwnd);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = TRAY;
    d.hIcon = LoadIconW(GetModuleHandleW(null()), 1 as _);
    for (to, from) in d.szTip.iter_mut().zip(wide(&format!("AltRing v{}: тащите файл и зажмите Alt", env!("CARGO_PKG_VERSION")))) { *to = from; }
    Shell_NotifyIconW(NIM_ADD, &d);
}
fn reg(args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("reg").args(args).creation_flags(0x0800_0000).output().is_ok_and(|o| o.status.success())
}

use std::time::{Duration, Instant};
static SETTINGS: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// ход ручной проверки: переживает закрытие окна, поэтому паузу нельзя обойти, открыв его заново
#[derive(Default)]
struct Manual { busy: bool, asked: Option<Instant>, answer: Option<Result<Option<update::Release>, ()>>, pressed: bool }
static MANUAL: Mutex<Manual> = Mutex::new(Manual { busy: false, asked: None, answer: None, pressed: false });
/// пауза между нажатиями: у GitHub без входа всего 60 запросов в час
const CHECK_PAUSE: u64 = 10;

fn manual() -> std::sync::MutexGuard<'static, Manual> { MANUAL.lock().unwrap_or_else(|e| e.into_inner()) }

fn ask_site() {
    let mut m = manual();
    if m.busy || m.asked.is_some_and(|a| a.elapsed().as_secs() < CHECK_PAUSE) { return; }
    (m.busy, m.asked, m.answer) = (true, Some(Instant::now()), None);
    let beta = setting("beta") != 0;
    std::thread::spawn(move || {
        let answer = update::latest(beta);
        let mut m = manual();
        (m.busy, m.answer, m.asked) = (false, Some(answer), Some(Instant::now()));
    });
}

fn settings_values() -> settings::Values {
    use settings::Button;
    let mut v = settings::Values { lang: setting("lang").min(6), replace: setting("replace") != 0, auto_update: setting("update_off") == 0, beta: setting("beta") != 0, ..Default::default() };
    let m = manual();
    v.pressed = m.pressed;
    let since = m.asked.map_or(Duration::MAX, |a| a.elapsed());
    v.button = if m.busy { Button::Busy(since.as_secs_f32() * 7.0) } else if since.as_secs() < CHECK_PAUSE { Button::Wait(CHECK_PAUSE - since.as_secs()) } else { Button::Ready };
    match &m.answer {
        Some(Err(())) => { v.verdict = t("Нет соединения с сайтом").into(); v.found = t("Проверьте подключение к интернету").into(); }
        Some(Ok(None)) => v.verdict = t("Выпусков на сайте нет").into(),
        Some(Ok(Some(r))) => {
            let newer = update::is_newer(&r.tag, env!("CARGO_PKG_VERSION"));
            v.verdict = t(if newer { "Доступно обновление" } else { "Новой версии нет" }).into();
            v.found = format!("{} · {}", r.tag, t(if r.pre { "пре-релиз" } else { "релиз" }));
            if !r.commit.is_empty() { v.found += &format!(" · {} {}", t("коммит"), r.commit); }
            // выпуск с тем же номером версии тоже можно поставить: сборка на сайте могла обновиться
            v.install = t(if newer { "Обновить" } else { "Установить заново" }).into();
        }
        None => {}
    }
    v
}

fn settings_scale() -> f32 {
    unsafe {
        let dc = GetDC(null_mut());
        let dpi = GetDeviceCaps(dc, LOGPIXELSY as _);
        ReleaseDC(null_mut(), dc);
        settings::scale(dpi, GetSystemMetrics(SM_CYSCREEN))
    }
}

unsafe fn settings_draw(hwnd: HWND) {
    let Some(font) = FONT.get() else { return };
    blit(hwnd, &settings::render(font, &settings_values(), PALETTE.load(Relaxed), accent_rgb(), settings_scale()), 255);
}

/// окно настроек одно: повторный вызов выводит его вперёд
unsafe fn open_settings() {
    let old = SETTINGS.load(Relaxed) as HWND;
    if !old.is_null() && IsWindow(old) != 0 { SetForegroundWindow(old); return; }
    let mut area: RECT = zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
    let k = settings_scale();
    let (w, h) = ((settings::W * k).round() as i32, (settings::H * k).round() as i32);
    let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, wide("AltRingSettings").as_ptr(), null(), WS_POPUP,
        area.left + (area.right - area.left - w) / 2, (area.top + (area.bottom - area.top - h) / 2).max(area.top), w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null());
    SETTINGS.store(hwnd as isize, Relaxed);
    manual().pressed = false;
    settings_draw(hwnd);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    // для крутящегося индикатора и отсчёта паузы
    SetTimer(hwnd, 3, 50, None);
}

unsafe extern "system" fn settings_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let k = settings_scale();
    let (x, y) = ((l as i16) as f32, ((l >> 16) as i16) as f32);
    match msg {
        WM_NCHITTEST => {
            let mut r: RECT = zeroed();
            GetWindowRect(hwnd, &mut r);
            return if settings::caption((x - r.left as f32) / k, (y - r.top as f32) / k) { HTCAPTION as LRESULT } else { HTCLIENT as LRESULT };
        }
        WM_KEYDOWN if w as u16 == VK_ESCAPE => { DestroyWindow(hwnd); }
        WM_TIMER => {
            // перерисовываем, только пока что-то меняется
            let moving = manual().asked.is_some_and(|a| a.elapsed().as_secs() <= CHECK_PAUSE) || manual().busy;
            if moving { settings_draw(hwnd); }
        }
        WM_LBUTTONUP => {
            if std::mem::take(&mut manual().pressed) { ReleaseCapture(); settings_draw(hwnd); }
        }
        WM_LBUTTONDOWN => {
            use settings::Act;
            match settings::hit(x / k, y / k) {
                Some(Act::Close) => { DestroyWindow(hwnd); return 0; }
                Some(Act::Lang(i)) => { save("lang", i); apply_language(); }
                Some(Act::Replace) => { let on = setting("replace") == 0; save("replace", usize::from(on)); editor::REPLACE.store(on, Relaxed); }
                Some(Act::AutoUpdate) => save("update_off", usize::from(setting("update_off") == 0)),
                // другая ветка - прежний ответ больше не о ней
                Some(Act::Beta) => { save("beta", usize::from(setting("beta") == 0)); let mut m = manual(); if !m.busy { m.answer = None; } }
                Some(Act::Check) => {
                    ask_site();
                    if manual().busy { manual().pressed = true; SetCapture(hwnd); }
                }
                Some(Act::Install) => {
                    let found = match &manual().answer { Some(Ok(Some(r))) => Some(r.clone()), _ => None };
                    if let Some(r) = found {
                        *OFFER.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                        DestroyWindow(hwnd);
                        install_update();
                    }
                    return 0;
                }
                None => return 0,
            }
            settings_draw(hwnd);
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

/// в трее только частое: настройки, автозапуск, выход
/// цвет выделения, заданный модулем (старший байт - признак)
static MOD_ACCENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn run_module(module: PathBuf, button: modules::Button, files: Vec<PathBuf>, values: Vec<f32>) {
    let id = card(None, t("Обработка").into(), button.title.clone(), None, true);
    std::thread::spawn(move || {
        match modules::run(&module, &button, &files, &values) {
            Ok((made, said)) => {
                if let Some(first) = files.first() { desktop::settle(first, &made); }
                let title = said.last().cloned().unwrap_or_else(|| t("Готово").into());
                card(Some(id), title, button.title, made.into_iter().next(), false);
            }
            Err(e) => { card(Some(id), e, button.title, None, false); }
        }
    });
}

enum Panel {
    Manager(Option<usize>),
    Form { module: PathBuf, button: modules::Button, files: Vec<PathBuf>, values: Vec<f32>, grab: Option<usize>, listen: Option<Box<Listen>> },
}
/// прослушивание в окне модуля
#[derive(Default)]
struct Listen {
    /// звук для спектра; пока читается, пуст
    samples: std::sync::Arc<std::sync::OnceLock<Vec<i16>>>,
    player: Option<std::process::Child>,
    /// с какого места и когда запущено
    from: f64, since: Option<Instant>,
    /// фильтр, с которым играет сейчас
    chain: String, restarted: Option<Instant>,
}
const RATE: u32 = 44100;
impl Listen {
    fn new(file: &std::path::Path) -> Box<Listen> {
        let l = Listen::default();
        let (samples, file) = (l.samples.clone(), file.to_path_buf());
        std::thread::spawn(move || { let _ = samples.set(media::decode_mono(&file, RATE)); });
        Box::new(l)
    }
    fn length(&self) -> f64 { self.samples.get().map_or(0.0, |s| s.len() as f64 / RATE as f64) }
    fn position(&self) -> f64 { self.from + self.since.map_or(0.0, |s| s.elapsed().as_secs_f64()) }
    fn stop(&mut self) {
        self.from = self.position();
        self.since = None;
        if let Some(mut p) = self.player.take() { let _ = p.kill(); let _ = p.wait(); }
    }
    fn play(&mut self, file: &std::path::Path, chain: String) {
        self.stop();
        if self.length() > 0.0 && self.from >= self.length() - 0.1 { self.from = 0.0; }
        self.player = media::preview_audio(file, self.from, &chain).ok();
        self.since = self.player.is_some().then(Instant::now);
        (self.chain, self.restarted) = (chain, Some(Instant::now()));
    }
    fn view(&self, active: Option<usize>) -> panel::Preview {
        let (at, length) = (self.position(), self.length());
        let start = (at * RATE as f64) as usize;
        let spectrum = match (self.since, self.samples.get()) {
            (Some(_), Some(s)) if start + 2048 <= s.len() => panel::spectrum(&s[start..start + 2048], RATE),
            _ => Vec::new(),
        };
        let at = if length > 0.0 { at.min(length) } else { at };
        panel::Preview { playing: self.since.is_some(), ratio: if length > 0.0 { (at / length) as f32 } else { 0.0 }, time: format!("{}:{:02}", at as u64 / 60, at as u64 % 60), spectrum, active }
    }
}
/// окно модулей просит перерисоваться (после установки из другого потока)
const PANEL_REFRESH: u32 = WM_APP + 9;
static PANEL: Mutex<Option<(isize, Panel)>> = Mutex::new(None);
fn panel_state() -> std::sync::MutexGuard<'static, Option<(isize, Panel)>> { PANEL.lock().unwrap_or_else(|e| e.into_inner()) }

fn panel_layout(p: &Panel) -> panel::Layout {
    match p {
        Panel::Manager(open) => panel::manager(&modules::all(), *open),
        Panel::Form { button, values, listen, grab, .. } => panel::form(&button.title, &button.window, values, listen.as_ref().map(|l| l.view(*grab)).as_ref()),
    }
}

/// перерисовать окно; размер меняется вместе с числом модулей
unsafe fn panel_draw(hwnd: HWND) {
    let Some(font) = FONT.get() else { return };
    let map = match panel_state().as_ref() {
        Some((_, p)) => panel::render(font, &panel_layout(p), PALETTE.load(Relaxed), accent_rgb(), settings_scale()),
        None => return,
    };
    SetWindowPos(hwnd, null_mut(), 0, 0, map.width() as i32, map.height() as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    blit(hwnd, &map, 255);
}

/// окно модулей одно: новое заменяет прежнее
unsafe fn open_panel(p: Panel) {
    let old = panel_state().as_ref().map(|(h, _)| *h);
    if let Some(h) = old { DestroyWindow(h as HWND); }
    let mut area: RECT = zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
    let l = panel_layout(&p);
    let k = settings_scale();
    let (w, h) = ((l.w * k).round() as i32, (l.h * k).round() as i32);
    let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, wide("AltRingPanel").as_ptr(), null(), WS_POPUP,
        area.left + (area.right - area.left - w) / 2, (area.top + (area.bottom - area.top - h) / 2).max(area.top), w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null());
    *panel_state() = Some((hwnd as isize, p));
    panel_draw(hwnd);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    // для спектра во время прослушивания
    SetTimer(hwnd, 4, 40, None);
}

fn ask(question: &str) -> bool { unsafe { MessageBoxW(null_mut(), wide(question).as_ptr(), wide("AltRing").as_ptr(), MB_YESNO | MB_ICONQUESTION | MB_TOPMOST) == IDYES } }

/// установка только после вопроса: кто автор, что умеет и что модулю нужно; модуль с тем же именем заменяется
fn install_module(name: &str, source: &str) {
    let m = modules::parse(std::path::Path::new(name), source);
    if !m.error.is_empty() { card(None, t("Модуль не установлен").into(), m.error, None, false); return; }
    let old = modules::all().into_iter().find(|o| o.name == m.name);
    let buttons: Vec<&str> = m.buttons.iter().map(|b| b.title.as_str()).collect();
    let head = match &old {
        Some(o) => format!("{}: {}\n{} → {}", t("Заменить модуль"), m.name, o.version, m.version),
        None => format!("{}: {} {}", t("Установить модуль"), m.name, m.version),
    };
    let question = format!("{head}\n\n{}\n\n{}: {}\n{}: {}\n{}: {}", m.description, t("Автор"), m.author, t("доступ"), m.needs, t("Кнопки"), buttons.join(", "));
    if !ask(&question) { return; }
    let _ = std::fs::create_dir_all(modules::dir());
    // замена идёт в тот же файл, выключенный модуль остаётся выключенным
    let target = old.map_or_else(|| {
        let stem: String = std::path::Path::new(name).file_stem().unwrap_or_default().to_string_lossy().chars().filter(|c| c.is_alphanumeric() || "-_".contains(*c)).take(40).collect();
        let stem = if stem.is_empty() { "module".to_string() } else { stem };
        (1..100).map(|i| modules::dir().join(if i == 1 { format!("{stem}.lua") } else { format!("{stem}_{i}.lua") }))
            .find(|p| !p.exists() && !p.with_extension("lua.off").exists()).unwrap_or_else(|| modules::dir().join(format!("{stem}.lua")))
    }, |o| o.file);
    if std::fs::write(target, source).is_err() { card(None, t("Модуль не установлен").into(), String::new(), None, false); return; }
    card(None, t("Модуль установлен").into(), m.name, None, false);
    let open = panel_state().as_ref().map(|(h, _)| *h);
    if let Some(h) = open { unsafe { PostMessageW(h as HWND, PANEL_REFRESH, 0, 0); } }
}

unsafe fn pick_module() -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut buffer = [0u16; 1024];
    let filter: Vec<u16> = "AltRing module (*.lua)\0*.lua\0\0".encode_utf16().collect();
    let mut o: OPENFILENAMEW = zeroed();
    o.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    o.lpstrFilter = filter.as_ptr();
    o.lpstrFile = buffer.as_mut_ptr();
    o.nMaxFile = buffer.len() as u32;
    o.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR;
    (GetOpenFileNameW(&mut o) != 0).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..buffer.iter().position(|&c| c == 0).unwrap_or(0)])))
}

unsafe fn clipboard_text() -> String {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    if OpenClipboard(null_mut()) == 0 { return String::new(); }
    let h = GetClipboardData(13 /* CF_UNICODETEXT */);
    let mut out = String::new();
    if !h.is_null() {
        let p = GlobalLock(h as _) as *const u16;
        if !p.is_null() {
            let n = (0..2000).take_while(|&i| *p.add(i) != 0).count();
            out = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            GlobalUnlock(h as _);
        }
    }
    CloseClipboard();
    out.trim().to_string()
}

fn install_from_link(link: String) {
    // ссылка на страницу файла GitHub превращается в ссылку на сам файл
    let url = if link.starts_with("https://github.com/") { link.replacen("github.com", "raw.githubusercontent.com", 1).replacen("/blob/", "/", 1) } else { link };
    if !url.starts_with("https://") || !url.ends_with(".lua") { card(None, t("Модуль не установлен").into(), t("В буфере нет ссылки на .lua").into(), None, false); return; }
    std::thread::spawn(move || {
        let out = media::quiet("curl.exe").args(["-sS", "-L", "-f", "-m", "20", "--max-filesize", "262144", "--proto", "=https", &url]).output();
        match out {
            Ok(o) if o.status.success() => install_module(url.rsplit('/').next().unwrap_or("module.lua"), &String::from_utf8_lossy(&o.stdout)),
            _ => { card(None, t("Не удалось скачать").into(), String::new(), None, false); }
        }
    });
}

unsafe fn panel_click(hwnd: HWND, tag: panel::Tag) {
    use panel::Tag;
    let nth = |i: usize| modules::all().into_iter().nth(i);
    match tag {
        Tag::None => return,
        Tag::Close => { DestroyWindow(hwnd); return; }
        Tag::Toggle(i) => if let Some(m) = nth(i) {
            let name = m.file.to_string_lossy();
            let to = name.strip_suffix(".off").map_or_else(|| format!("{name}.off"), str::to_string);
            let _ = std::fs::rename(&m.file, to);
        },
        Tag::Delete(i) => if let Some(m) = nth(i) { if ask(&format!("{} «{}»?", t("Удалить модуль"), m.name)) { let _ = std::fs::remove_file(m.file); } },
        Tag::AddFile => if let Some(f) = pick_module() {
            if let Ok(source) = std::fs::read_to_string(&f) { install_module(&f.file_name().unwrap_or_default().to_string_lossy(), &source); }
        },
        Tag::AddLink => install_from_link(clipboard_text()),
        Tag::Template => {
            let _ = std::fs::create_dir_all(modules::dir());
            let file = modules::dir().join("template.lua.off");
            if !file.exists() { let _ = std::fs::write(&file, modules::TEMPLATE); }
            let _ = std::process::Command::new("explorer").arg(format!("/select,{}", file.display())).spawn();
        }
        Tag::Info(i) => if let Some((_, Panel::Manager(open))) = panel_state().as_mut() { *open = if *open == Some(i) { None } else { Some(i) }; },
        Tag::Control(_) | Tag::Apply | Tag::Graph | Tag::Play | Tag::Seek => {}
    }
    panel_draw(hwnd);
}

unsafe extern "system" fn panel_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let k = settings_scale();
    let (x, y) = ((l as i16) as f32 / k, ((l >> 16) as i16) as f32 / k);
    match msg {
        WM_NCHITTEST => {
            let mut r: RECT = zeroed();
            GetWindowRect(hwnd, &mut r);
            let (px, py) = (((l as i16) as i32 - r.left) as f32 / k, (((l >> 16) as i16) as i32 - r.top) as f32 / k);
            let header = py < 54.0 && px < (r.right - r.left) as f32 / k - 56.0;
            return if header { HTCAPTION as LRESULT } else { HTCLIENT as LRESULT };
        }
        WM_KEYDOWN if w as u16 == VK_ESCAPE => { DestroyWindow(hwnd); }
        PANEL_REFRESH => panel_draw(hwnd),
        WM_DESTROY => {
            let mut p = panel_state();
            if p.as_ref().is_some_and(|(h, _)| *h == hwnd as isize) {
                if let Some((_, Panel::Form { listen: Some(l), .. })) = p.as_mut() { l.stop(); }
                *p = None;
            }
        }
        WM_TIMER => {
            let mut playing = false;
            if let Some((_, Panel::Form { listen: Some(l), .. })) = panel_state().as_mut() {
                playing = l.since.is_some();
                if playing && l.length() > 0.0 && l.position() >= l.length() { l.stop(); }
            }
            if playing { panel_draw(hwnd); }
        }
        WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP => {
            // замок отпускается до вызовов Windows: они сами присылают окну сообщения
            let (mut tag, mut apply, mut changed) = (panel::Tag::None, None, false);
            if let Some((_, p)) = panel_state().as_mut() {
                // список модулей читается с диска, поэтому движение мыши по нему ничего не считает
                if msg != WM_LBUTTONDOWN && matches!(p, Panel::Manager(_)) { return 0; }
                let layout = panel_layout(p);
                let under = panel::hit(&layout, x, y).cloned();
                if msg == WM_LBUTTONDOWN { tag = under.as_ref().map_or(panel::Tag::None, |e| e.tag); }
                if let Panel::Form { module, button, files, values, grab, listen } = p {
                    let file = files.first().cloned().unwrap_or_default();
                    let mut start = false;
                    if msg == WM_LBUTTONDOWN {
                        match tag {
                            panel::Tag::Control(i) => match button.window[i].kind.as_str() {
                                "toggle" => values[i] = 1.0 - values[i],
                                "choice" => values[i] = if values[i] >= button.window[i].max { 1.0 } else { values[i] + 1.0 },
                                _ => *grab = Some(i),
                            },
                            panel::Tag::Graph => *grab = under.as_ref().and_then(|e| panel::nearest(e, x)),
                            panel::Tag::Play => if let Some(l) = listen { if l.since.is_some() { l.stop(); } else { start = true; } },
                            panel::Tag::Seek => if let (Some(l), Some(e)) = (listen.as_mut(), under.as_ref()) {
                                let was = l.since.is_some();
                                l.stop();
                                l.from = l.length() * ((x - e.r.0) / (e.r.2 - 72.0)).clamp(0.0, 1.0) as f64;
                                start = was;
                            },
                            panel::Tag::Apply => apply = Some((module.clone(), button.clone(), files.clone(), values.clone())),
                            _ => {}
                        }
                        changed = true;
                    }
                    if let Some(i) = *grab {
                        let graph = button.window[i].hz > 0.0;
                        let under = layout.elems.iter().find(|e| if graph { e.tag == panel::Tag::Graph } else { e.tag == panel::Tag::Control(i) });
                        if let Some(e) = under { values[i] = panel::drag(e, &button.window[i], x, y); changed = true; }
                    }
                    if msg == WM_LBUTTONUP { changed |= grab.take().is_some(); }
                    // играющий звук догоняет ползунки: сразу после отпускания и не чаще двух раз в секунду при перетаскивании
                    if let Some(l) = listen {
                        let due = msg != WM_MOUSEMOVE || l.restarted.is_none_or(|r| r.elapsed() > Duration::from_millis(500));
                        if start || (l.since.is_some() && changed && due) {
                            let chain = modules::preview_filter(module, button, values).unwrap_or_default();
                            if start || chain != l.chain { l.play(&file, chain); }
                        }
                    }
                }
            }
            if msg == WM_LBUTTONDOWN { SetCapture(hwnd); }
            if msg == WM_LBUTTONUP { ReleaseCapture(); }
            if let Some((module, button, files, values)) = apply {
                DestroyWindow(hwnd);
                run_module(module, button, files, values);
            } else if matches!(tag, panel::Tag::Control(_) | panel::Tag::Graph | panel::Tag::Play | panel::Tag::Seek) || (changed && tag == panel::Tag::None) {
                panel_draw(hwnd);
            } else if tag != panel::Tag::None {
                ReleaseCapture();
                panel_click(hwnd, tag);
            }
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

unsafe fn tray_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING, 2, wide(t("Настройки")).as_ptr());
    AppendMenuW(menu, MF_STRING, 4, wide(t("Модули")).as_ptr());
    let auto = reg(&["query", RUN, "/v", "AltRing"]);
    AppendMenuW(menu, if auto { MF_CHECKED } else { MF_UNCHECKED }, 3, wide(t("Запускать вместе с Windows")).as_ptr());
    AppendMenuW(menu, MF_STRING, 1, wide(t("Выход")).as_ptr());
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let choice = TrackPopupMenu(menu, TPM_RETURNCMD, p.x, p.y, 0, hwnd, null()) as usize;
    DestroyMenu(menu);
    match choice {
        1 => { Shell_NotifyIconW(NIM_DELETE, &tray_data(hwnd)); PostQuitMessage(0); }
        2 => open_settings(),
        4 => open_panel(Panel::Manager(None)),
        3 if auto => { reg(&["delete", RUN, "/v", "AltRing", "/f"]); }
        3 => { let exe = format!("\"{}\"", std::env::current_exe().unwrap_or_default().display()); reg(&["add", RUN, "/v", "AltRing", "/d", &exe, "/f"]); }
        _ => {}
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => { tick(hwnd); toast_tick(); }
        WM_SETTINGCHANGE => refresh(),
        EDIT_OPEN => { let job = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take(); if let Some((f, m)) = job { open_editor(f, m); } }
        TRAY if l as u32 == WM_RBUTTONUP => tray_menu(hwnd),
        TRAY if l as u32 == WM_LBUTTONUP => open_settings(),
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

pub fn run() {
    unsafe {
        CreateMutexW(null(), 1, wide("AltRing").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS { return; }
        SetProcessDPIAware();
        let _ = OleInitialize(None);
        apply_language();
        refresh();
        let vendor = gpu();
        std::thread::spawn(move || {
            media::ensure_ffmpeg();
            media::detect(vendor);
            *CODECS.lock().unwrap_or_else(|e| e.into_inner()) = media::codec_items();
        });
        if let Some(font) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf").ok().and_then(|b| ab_glyph::FontVec::try_from_vec(b).ok()) { let _ = FONT.set(font); }
        let class = wide("AltRing");
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = GetModuleHandleW(null());
        wc.lpszClassName = class.as_ptr();
        wc.hIcon = LoadIconW(wc.hInstance, 1 as _);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, class.as_ptr(), class.as_ptr(), WS_POPUP,
            0, 0, 480, 480, null_mut(), null_mut(), wc.hInstance, null());
        let target: IDropTarget = Target(hwnd).into();
        let _ = RegisterDragDrop(ComWnd(hwnd as _), &target);
        for (name, handler) in [("AltRingToast", toast_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), ("AltRingPin", pin_proc), ("AltRingPick", pick_proc), ("AltRingEdit", edit_proc), ("AltRingTask", task_proc), ("AltRingSettings", settings_proc), ("AltRingPanel", panel_proc), ("AltRingFocus", plain_proc)] {
            let name = wide(name);
            let mut extra: WNDCLASSW = zeroed();
            extra.lpfnWndProc = Some(handler);
            extra.hInstance = wc.hInstance;
            extra.lpszClassName = name.as_ptr();
            extra.hCursor = wc.hCursor;
            extra.style = CS_DBLCLKS;
            if name == wide("AltRingFocus") { extra.hbrBackground = GetStockObject(BLACK_BRUSH) as HBRUSH; }
            if name == wide("AltRingTask") { extra.hIcon = wc.hIcon; }
            RegisterClassW(&extra);
        }
        TOAST.store(CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE, wide("AltRingToast").as_ptr(), null(), WS_POPUP,
            0, 0, 320, draw::CARD as i32, null_mut(), null_mut(), wc.hInstance, null()) as isize, Relaxed);
        add_tray(hwnd);
        MAIN.store(hwnd as isize, Relaxed);
        schedule_update_check(20);
        SetTimer(hwnd, 1, 30, None);
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
