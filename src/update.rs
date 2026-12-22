//! Обновления: номер последнего выпуска берётся с GitHub, новый exe скачивается и подменяет запущенный.
use crate::media::quiet;
use std::path::Path;

pub const REPO: &str = "BigFloppa9/AltRing";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub tag: String,
    /// прямая ссылка на exe выпуска; пусто, если в выпуске его нет
    pub url: String,
}

#[derive(Debug, PartialEq)]
pub enum Check { Newer(Release), Same, Offline }

/// «v1.2.0» -> [1, 2, 0]
fn version(tag: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = tag.trim().trim_start_matches(['v', 'V']).split('.')
        .filter_map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok()).collect();
    (!parts.is_empty()).then(|| [parts[0], *parts.get(1).unwrap_or(&0), *parts.get(2).unwrap_or(&0)])
}

pub fn is_newer(tag: &str, current: &str) -> bool {
    matches!((version(tag), version(current)), (Some(a), Some(b)) if a > b)
}

/// значение строкового поля JSON после позиции from и позиция за ним
fn field(json: &str, key: &str, from: usize) -> Option<(String, usize)> {
    let pat = format!("\"{key}\"");
    let i = json.get(from..)?.find(&pat)? + from + pat.len();
    let rest = &json[i..];
    let q = rest.find('"')?;
    if rest[..q].trim() != ":" { return None; }
    let body = &rest[q + 1..];
    let end = body.find('"')?;
    Some((body[..end].replace("\\/", "/"), i + q + 1 + end + 1))
}

/// выпуск из ответа GitHub: тег и ссылка на exe
pub fn parse_release(json: &str) -> Option<Release> {
    let (tag, _) = field(json, "tag_name", 0)?;
    let (mut url, mut at) = (String::new(), 0);
    while let Some((u, next)) = field(json, "browser_download_url", at) {
        at = next;
        if u.to_lowercase().ends_with(".exe") && (url.is_empty() || u.contains("AltRing")) { url = u; }
    }
    Some(Release { tag, url })
}

/// спрашивает GitHub о последнем выпуске; нет ответа - Offline, нет выпусков - Same
pub fn check(current: &str) -> Check {
    let program = if cfg!(windows) { "curl.exe" } else { "curl" };
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let out = quiet(program).args(["-sS", "-L", "-m", "12", "-A", "AltRing", "-H", "Accept: application/vnd.github+json", &url]).output();
    let Ok(out) = out else { return Check::Offline };
    if !out.status.success() || out.stdout.is_empty() { return Check::Offline; }
    match parse_release(&String::from_utf8_lossy(&out.stdout)) {
        Some(r) if is_newer(&r.tag, current) => Check::Newer(r),
        _ => Check::Same,
    }
}

pub fn download(url: &str, dest: &Path) -> bool {
    let program = if cfg!(windows) { "curl.exe" } else { "curl" };
    let ok = quiet(program).args(["-sS", "-L", "-f", "-m", "900", "-A", "AltRing", "-o"]).arg(dest).arg(url).status().is_ok_and(|s| s.success());
    ok && dest.metadata().is_ok_and(|m| m.len() > 1_000_000)
}

/// сценарий замены: ждёт выхода программы, подменяет файл, запускает заново и удаляет себя
pub fn script(new: &Path, current: &Path) -> String {
    format!("@echo off\r\nping -n 3 127.0.0.1 >nul\r\nfor /l %%i in (1,1,30) do (\r\n  move /y \"{new}\" \"{cur}\" >nul 2>&1 && goto done\r\n  ping -n 2 127.0.0.1 >nul\r\n)\r\n:done\r\nstart \"\" \"{cur}\"\r\ndel \"%~f0\"\r\n",
        new = new.display(), cur = current.display())
}

/// запускает сценарий замены; после этого программе нужно закрыться
pub fn apply(new: &Path) -> bool {
    let Ok(current) = std::env::current_exe() else { return false };
    let bat = new.with_extension("cmd");
    if std::fs::write(&bat, script(new, &current)).is_err() { return false; }
    quiet("cmd").arg("/C").arg(&bat).spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("v1.2.0", "1.1.0"));
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(!is_newer("v1.1.0", "1.1.0"));
        assert!(!is_newer("v1.0.9", "1.1.0"));
        assert!(!is_newer("nightly", "1.1.0"));
    }

    #[test]
    fn release_is_read_from_github_answer() {
        let json = r#"{"url":"https://api.github.com/x","tag_name":"v1.2.0","name":"AltRing 1.2.0","assets":[{"name":"notes.txt","browser_download_url":"https://github.com/BigFloppa9/AltRing/releases/download/v1.2.0/notes.txt"},{"name": "AltRing.exe","browser_download_url": "https:\/\/github.com\/BigFloppa9\/AltRing\/releases\/download\/v1.2.0\/AltRing.exe"}]}"#;
        let r = parse_release(json).unwrap();
        assert_eq!(r.tag, "v1.2.0");
        assert_eq!(r.url, "https://github.com/BigFloppa9/AltRing/releases/download/v1.2.0/AltRing.exe");
        // выпусков нет или лимит запросов: тега в ответе нет
        assert!(parse_release(r#"{"message":"Not Found"}"#).is_none());
        assert_eq!(parse_release(r#"{"tag_name":"v2.0.0","assets":[]}"#).unwrap().url, "");
    }

    #[test]
    fn script_swaps_and_restarts() {
        let s = script(Path::new(r"C:\Temp\AltRing\new.exe"), Path::new(r"C:\Tools\AltRing.exe"));
        assert!(s.contains(r#"move /y "C:\Temp\AltRing\new.exe" "C:\Tools\AltRing.exe""#));
        assert!(s.contains(r#"start "" "C:\Tools\AltRing.exe""#));
    }
}
