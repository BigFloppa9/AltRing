//! запуск без окна: те же действия, что в кольце, из командной строки (Linux; на Windows основное окно - кольцо)
use crate::{items, media};
use std::path::PathBuf;

const HELP: &str = "AltRing: действия над файлами из командной строки

  altring <действие> <файл>...        обычное действие, например: jpg, png, shrink, zip, mp3, bg, clean, merge
  altring cut <файл> <с> <по>         обрезать по времени (секунды)
  altring volume <файл> <дБ>          изменить громкость, например 6 или -3.5
  altring crop <файл> <x> <y> <w> <h> кадр в долях 0..1
  altring действия                    список действий по типам файлов
  altring --version

Результат кладётся рядом с исходным файлом (_clean, _nobg, _cut ...). Для bg нужен curl: модель (44 МБ) скачивается один раз.
Видео и аудио требуют ffmpeg в PATH.";

fn list() {
    for (kind, name) in [(0, "фото"), (1, "видео"), (2, "аудио"), (4, "PDF"), (5, "папка"), (3, "остальное")] {
        println!("{name}:");
        fn walk(v: &[items::Item], depth: usize) {
            for i in v {
                if !i.act.is_empty() { println!("{}{:<10} {}", "  ".repeat(depth + 1), i.act, i.label); }
                walk(&i.sub, depth + 1);
            }
        }
        walk(&items::ring(kind, &[], "", true, 2), 0);
    }
}

fn num(args: &[String], i: usize, what: &str) -> Result<f64, String> {
    args.get(i).and_then(|v| v.replace(',', ".").parse().ok()).ok_or_else(|| format!("не задано: {what}"))
}

pub fn run(args: Vec<String>) -> i32 {
    let Some(act) = args.first().map(String::as_str) else { println!("{HELP}"); return 0 };
    let file = || args.get(1).map(PathBuf::from).ok_or_else(|| "не задан файл".to_string());
    let result: Result<Vec<PathBuf>, String> = match act {
        "-h" | "--help" | "help" => { println!("{HELP}"); return 0 }
        "--version" | "-V" => { println!("AltRing {}", env!("CARGO_PKG_VERSION")); return 0 }
        "действия" | "list" => { list(); return 0 }
        "cut" => file().and_then(|f| Ok((f, num(&args, 2, "начало")?, num(&args, 3, "конец")?))).and_then(|(f, a, b)| media::cut(&f, a, b, None).map(|o| vec![o]).map_err(|e| e.to_string())),
        "volume" => file().and_then(|f| Ok((f, num(&args, 2, "дБ")? as f32))).and_then(|(f, db)| media::volume(&f, db).map(|o| vec![o]).map_err(|e| e.to_string())),
        "crop" => file().and_then(|f| Ok((f, [num(&args, 2, "x")? as f32, num(&args, 3, "y")? as f32, num(&args, 4, "w")? as f32, num(&args, 5, "h")? as f32])))
            .and_then(|(f, r)| media::crop(&f, r, 0, None).map(|o| vec![o]).map_err(|e| e.to_string())),
        _ => {
            let files: Vec<PathBuf> = args[1..].iter().map(PathBuf::from).collect();
            if files.is_empty() { Err("не заданы файлы".into()) } else {
                let before: Vec<Vec<PathBuf>> = files.iter().map(|f| near(f)).collect();
                let errors = media::run(&files, act, None);
                for (f, m) in &errors { eprintln!("{f}: {m}"); }
                let new = files.iter().zip(before).flat_map(|(f, b)| near(f).into_iter().filter(move |p| !b.contains(p))).collect();
                if errors.is_empty() { Ok(new) } else { for p in &new { println!("{}", p.display()); } return 1 }
            }
        }
    };
    match result {
        Ok(out) => { for p in out { println!("{}", p.display()); } 0 }
        Err(m) => { eprintln!("{m}"); 2 }
    }
}

/// файлы рядом с исходным: так находятся новые результаты
fn near(f: &std::path::Path) -> Vec<PathBuf> {
    let dir = f.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
    std::fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default()
}
