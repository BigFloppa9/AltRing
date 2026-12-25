//! результат кладётся на рабочем столе в свободную клетку рядом с исходным файлом, а не туда, куда его поставит Проводник
#[allow(unused_imports)]
use std::path::{Path, PathBuf};

/// ближайшая свободная клетка вокруг origin: сначала справа, потом снизу, слева, сверху и дальше по кругам
pub fn free_cell(occupied: &[(i32, i32)], origin: (i32, i32), step: (i32, i32), bounds: (i32, i32)) -> Option<(i32, i32)> {
    let (sx, sy) = (step.0.max(16), step.1.max(16));
    let free = |x: i32, y: i32| x >= 0 && y >= 0 && x + sx <= bounds.0 && y + sy <= bounds.1
        && !occupied.iter().any(|&(ox, oy)| (ox - x).abs() * 10 < sx * 6 && (oy - y).abs() * 10 < sy * 6);
    for r in 1..=12i32 {
        let mut ring: Vec<(i32, i32)> = (-r..=r).flat_map(|dy| (-r..=r).map(move |dx| (dx, dy))).filter(|&(dx, dy)| dx.abs().max(dy.abs()) == r).collect();
        ring.sort_by_key(|&(dx, dy)| (dx.abs() + dy.abs(), if dy == 0 && dx > 0 { 0 } else if dx == 0 && dy > 0 { 1 } else if dy == 0 { 2 } else if dx == 0 { 3 } else { 4 }, dx.abs()));
        if let Some((dx, dy)) = ring.into_iter().find(|&(dx, dy)| free(origin.0 + dx * sx, origin.1 + dy * sy)) { return Some((origin.0 + dx * sx, origin.1 + dy * sy)); }
    }
    None
}

#[cfg(windows)]
pub use win::{is_desktop, position, put, settle};

#[cfg(not(windows))]
pub fn is_desktop(_: &Path) -> bool { false }
#[cfg(not(windows))]
pub fn settle(_: &Path, _: &[PathBuf]) {}
#[cfg(not(windows))]
pub fn position(_: &Path) -> Option<(i32, i32)> { None }
#[cfg(not(windows))]
pub fn put(_: &Path, _: (i32, i32)) {}

#[cfg(windows)]
mod win {
    use super::free_cell;
    use std::path::{Path, PathBuf};
    use windows::{
        core::{Interface, HSTRING, VARIANT},
        Win32::{
            Foundation::POINT,
            System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IServiceProvider, CLSCTX_ALL, COINIT_APARTMENTTHREADED},
            UI::{Shell::{ILFindLastID, ILFree, ILIsEqual, IFolderView, IShellBrowser, IShellWindows, SHGetKnownFolderPath, SHParseDisplayName, ShellWindows, FOLDERID_Desktop, FOLDERID_PublicDesktop, KF_FLAG_DEFAULT, SID_STopLevelBrowser, SVGIO_ALLVIEW, SWC_DESKTOP, SWFO_NEEDDISPATCH}, Shell::Common::ITEMIDLIST, WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN}},
        },
    };

    unsafe fn known(id: &windows::core::GUID) -> Option<PathBuf> {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }

    fn same(a: &Path, b: &Path) -> bool { a.to_string_lossy().trim_end_matches('\\').eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches('\\')) }

    /// папка - рабочий стол (свой или общий)
    pub fn is_desktop(dir: &Path) -> bool {
        unsafe { [&FOLDERID_Desktop, &FOLDERID_PublicDesktop].iter().filter_map(|id| known(id)).any(|d| same(&d, dir)) }
    }

    unsafe fn view() -> windows::core::Result<IFolderView> {
        let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut hwnd = 0;
        let disp = shell.FindWindowSW(&VARIANT::from(0i32), &VARIANT::default(), SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        let sp: IServiceProvider = disp.cast()?;
        let browser: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser)?;
        browser.QueryActiveShellView()?.cast()
    }

    /// (полный идентификатор, последний его элемент): ILFree нужен только полному
    unsafe fn pidl(p: &Path) -> Option<(*mut ITEMIDLIST, *const ITEMIDLIST)> {
        let mut abs: *mut ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(p.as_os_str()), None, &mut abs, 0, None).ok()?;
        (!abs.is_null()).then(|| (abs, ILFindLastID(abs) as *const ITEMIDLIST))
    }

    unsafe fn go(origin: &Path, new: &Path) -> Option<()> {
        let v = view().ok()?;
        let (o_abs, o) = pidl(origin)?;
        let (n_abs, n) = pidl(new)?;
        // Проводник замечает новый файл не сразу
        let mut at = None;
        for _ in 0..30 {
            if let Ok(p) = v.GetItemPosition(n) { at = Some(p); break; }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let result = (|| {
            at?;
            let from = v.GetItemPosition(o).ok()?;
            let mut step = POINT::default();
            v.GetSpacing(&mut step).ok()?;
            let count = v.ItemCount(SVGIO_ALLVIEW).ok()?;
            let mut busy = Vec::new();
            for i in 0..count {
                let Ok(item) = v.Item(i) else { continue };
                if !ILIsEqual(item, n).as_bool() { if let Ok(p) = v.GetItemPosition(item) { busy.push((p.x, p.y)); } }
                ILFree(Some(item));
            }
            let right = busy.iter().map(|b| b.0).max().unwrap_or(0) + step.x;
            let bounds = (GetSystemMetrics(SM_CXVIRTUALSCREEN).max(right), GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1));
            let (x, y) = free_cell(&busy, (from.x, from.y), (step.x, step.y), bounds)?;
            let pt = POINT { x, y };
            // 0x80 - SVSI_POSITIONITEM: только переставить, не выделяя
            v.SelectAndPositionItems(1, &n, Some(&pt), 0x80).ok()
        })();
        ILFree(Some(o_abs));
        ILFree(Some(n_abs));
        result
    }

    /// где на рабочем столе лежит значок файла (None - файл не на рабочем столе)
    pub fn position(file: &Path) -> Option<(i32, i32)> {
        if !is_desktop(file.parent()?) { return None; }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let v = view().ok()?;
            let (abs, item) = pidl(file)?;
            let at = v.GetItemPosition(item).ok();
            ILFree(Some(abs));
            at.map(|p| (p.x, p.y))
        }
    }

    /// поставить значок на заданное место (после замены файла он иначе уезжает в свободную клетку)
    pub fn put(file: &Path, at: (i32, i32)) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let (Ok(v), Some((abs, item))) = (view(), pidl(file)) else { return };
            // Проводник замечает перемены не сразу и может переставить значок ещё раз
            for _ in 0..15 {
                std::thread::sleep(std::time::Duration::from_millis(200));
                let pt = POINT { x: at.0, y: at.1 };
                if v.GetItemPosition(item).is_ok_and(|p| p != pt) { let _ = v.SelectAndPositionItems(1, &item, Some(&pt), 0x80); }
            }
            ILFree(Some(abs));
        }
    }

    /// новые файлы на рабочем столе встают рядом с origin; вызывается из рабочего потока
    pub fn settle(origin: &Path, new: &[PathBuf]) {
        let (Some(o), true) = (origin.parent(), !new.is_empty()) else { return };
        if !is_desktop(o) { return; }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            for f in new { go(origin, f); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::free_cell;

    #[test]
    fn takes_the_cell_on_the_right_first() {
        assert_eq!(free_cell(&[(100, 100)], (100, 100), (75, 90), (1920, 1080)), Some((175, 100)));
    }

    #[test]
    fn skips_busy_cells_and_then_goes_below() {
        let busy = [(100, 100), (175, 100)];
        assert_eq!(free_cell(&busy, (100, 100), (75, 90), (1920, 1080)), Some((100, 190)));
    }

    #[test]
    fn stays_on_screen() {
        // справа край экрана: выбирается клетка, которая помещается
        let got = free_cell(&[(1845, 100)], (1845, 100), (75, 90), (1920, 1080)).unwrap();
        assert!(got.0 + 75 <= 1920 && got.0 >= 0 && got.1 >= 0, "{got:?}");
        assert_ne!(got, (1845, 100));
    }

    #[test]
    fn offset_icons_still_count_as_busy() {
        // значок чуть сдвинут с сетки: клетка рядом всё равно занята
        assert_eq!(free_cell(&[(100, 100), (180, 104)], (100, 100), (75, 90), (1920, 1080)), Some((100, 190)));
    }
}
