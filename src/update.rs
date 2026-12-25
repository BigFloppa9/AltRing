//! Обновления: номер последнего выпуска берётся с GitHub, новый exe скачивается и подменяет запущенный.
use crate::media::quiet;
use std::path::Path;

pub const REPO: &str = "BigFloppa9/AltRing";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub tag: String,
    /// прямая ссылка на exe выпуска; пусто, если в выпуске его нет
    pub url: String,
    /// помечен на GitHub как пре-релиз
    pub pre: bool,
    /// короткий номер коммита, из которого сделан выпуск; пусто, если узнать не вышло
    pub commit: String,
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
    let pre = json.split("\"prerelease\"").nth(1).is_some_and(|v| v.trim_start_matches([':', ' ']).starts_with("true"));
    Some(Release { tag, url, pre, commit: String::new() })
}

fn get(path: &str, accept: &str) -> Option<String> {
    let program = if cfg!(windows) { "curl.exe" } else { "curl" };
    let url = format!("https://api.github.com/repos/{REPO}/{path}");
    let out = quiet(program).args(["-sS", "-L", "-m", "12", "-A", "AltRing", "-H", &format!("Accept: {accept}"), &url]).output().ok()?;
    (out.status.success() && !out.stdout.is_empty()).then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// стабильная ветка - последний обычный релиз; бета - самый свежий выпуск, будь то релиз или пре-релиз
fn path(beta: bool) -> &'static str { if beta { "releases?per_page=1" } else { "releases/latest" } }

/// последний выпуск выбранной ветки с номером коммита: Err - нет связи, Ok(None) - выпусков нет
pub fn latest(beta: bool) -> Result<Option<Release>, ()> {
    let json = get(path(beta), "application/vnd.github+json").ok_or(())?;
    let Some(mut r) = parse_release(&json) else {
        // превышен лимит запросов и подобное: это не «выпусков нет»
        return if json.contains("rate limit") { Err(()) } else { Ok(None) };
    };
    if let Some(sha) = get(&format!("commits/{}", r.tag), "application/vnd.github.sha") {
        if sha.len() >= 40 && sha.trim().chars().all(|c| c.is_ascii_hexdigit()) { r.commit = sha[..7].to_string(); }
    }
    Ok(Some(r))
}

/// есть ли выпуск новее установленной версии
pub fn check(current: &str, beta: bool) -> Check {
    match latest(beta) {
        Err(()) => Check::Offline,
        Ok(Some(r)) if is_newer(&r.tag, current) => Check::Newer(r),
        Ok(_) => Check::Same,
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
    fn beta_takes_any_newest_release() {
        assert_eq!((path(false), path(true)), ("releases/latest", "releases?per_page=1"));
        let list = r#"[{"tag_name":"v1.2.0","draft":false,"prerelease": true,"assets":[]}]"#;
        assert!(parse_release(list).unwrap().pre);
        assert!(!parse_release(r#"{"tag_name":"v1.1.0","prerelease":false}"#).unwrap().pre);
        assert!(parse_release("[]").is_none());
    }

    #[test]
    fn script_swaps_and_restarts() {
        let s = script(Path::new(r"C:\Temp\AltRing\new.exe"), Path::new(r"C:\Tools\AltRing.exe"));
        assert!(s.contains(r#"move /y "C:\Temp\AltRing\new.exe" "C:\Tools\AltRing.exe""#));
        assert!(s.contains(r#"start "" "C:\Tools\AltRing.exe""#));
    }
}
