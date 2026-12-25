use crate::{items::Item, photo::{self, convert, free_path}};
use std::{error::Error, io::{BufRead, BufReader, Read, Write}, path::{Path, PathBuf}, process::{Command, Stdio}, sync::{Mutex, OnceLock}, time::Instant};

pub const VENDORS: [(&str, &str); 3] = [("VEN_10DE", "NVIDIA"), ("VEN_1002", "AMD"), ("VEN_8086", "Intel")];
/// обложка и теги остаются в файле
const TAGS: &str = "-map 0:a -map 0:v? -c:v copy -map_metadata 0 -id3v2_version 3";
const ENC: [&str; 3] = ["nvenc", "amf", "qsv"];
/// кодеки, которые видеокарта реально закодировала при запуске
pub static CODECS: OnceLock<(usize, Vec<usize>)> = OnceLock::new();

thread_local! {
    /// номер карточки уведомления, для которой работает этот поток (0 - никакой)
    pub static JOB: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}
/// готовность долгих работ: номер карточки, доля, начало
static PROG: Mutex<Vec<(u32, f32, Instant)>> = Mutex::new(Vec::new());

/// работа сообщает долю сделанного (0..1); без номера карточки ничего не делает
pub fn report(done: f32) {
    let id = JOB.with(|j| j.get());
    if id == 0 { return; }
    let mut g = PROG.lock().unwrap_or_else(|e| e.into_inner());
    match g.iter_mut().find(|p| p.0 == id) { Some(p) => p.1 = done, None => g.push((id, done, Instant::now())) }
}

/// доля готовности и оценка оставшихся секунд; None, пока работа не сообщила о себе
pub fn progress(id: u32) -> Option<(f32, f64)> {
    let g = PROG.lock().unwrap_or_else(|e| e.into_inner());
    let (_, done, start) = *g.iter().find(|p| p.0 == id)?;
    let done = done.clamp(0.0, 1.0);
    let left = if done > 0.02 { start.elapsed().as_secs_f64() * (1.0 - done) as f64 / done as f64 } else { 0.0 };
    Some((done, left))
}

/// оценка оставшегося времени, которая не дёргается: пересчёт раз в 2 секунды, уменьшение принимается сразу,
/// увеличение - только если оценка выросла три проверки подряд
pub struct Eta { base: f64, at: Instant, checked: Instant, rises: u8 }

impl Eta {
    pub fn new(raw: f64, now: Instant) -> Eta { Eta { base: raw, at: now, checked: now, rises: 0 } }
    /// что показывать сейчас, если сырая оценка raw
    pub fn show(&mut self, raw: f64, now: Instant) -> f64 {
        let cur = (self.base - now.saturating_duration_since(self.at).as_secs_f64()).max(0.0);
        if now.saturating_duration_since(self.checked).as_millis() < 2000 { return cur; }
        self.checked = now;
        if raw <= cur { self.base = raw; self.at = now; self.rises = 0; return raw; }
        self.rises += 1;
        if self.rises >= 3 { self.base = raw; self.at = now; self.rises = 0; return raw; }
        cur
    }
}

pub fn finish(id: u32) { PROG.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| p.0 != id); }

/// запускает ffmpeg с отчётом о ходе работы; total - длительность результата в секундах
fn run_progress(mut c: Command, out: &Path, total: f64) -> Result<std::process::ExitStatus, Box<dyn Error>> {
    // отчёт о ходе - до выходного файла: всё после него ffmpeg считает новым выходом
    c.args(["-nostats", "-progress", "pipe:1"]).arg(out).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn()?;
    // журнал ошибок читается отдельно, иначе заполненный канал остановит ffmpeg
    let err = child.stderr.take();
    let log = std::thread::spawn(move || { let mut s = String::new(); if let Some(mut e) = err { let _ = e.read_to_string(&mut s); } s });
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let (Some(us), true) = (line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()), total > 0.0) { report((us / 1e6 / total) as f32); }
        }
    }
    let status = child.wait()?;
    LAST_LOG.with(|l| *l.borrow_mut() = log.join().unwrap_or_default());
    Ok(status)
}
thread_local! { static LAST_LOG: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) }; }

/// 0 фото, 1 видео, 2 аудио, 3 остальное (и смесь разных типов)
pub fn kind(files: &[PathBuf]) -> usize {
    if !files.is_empty() && files.iter().all(|f| f.is_dir()) { return 5; }
    let one = |f: &PathBuf| match f.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str() {
        "jpg" | "jpeg" | "png" | "bmp" | "gif" | "tif" | "tiff" | "webp" => 0,
        "mp4" | "mov" | "mkv" | "avi" | "webm" => 1,
        "mp3" | "wav" | "m4a" | "flac" | "ogg" => 2,
        "pdf" => 4,
        _ => 3,
    };
    let first = files.first().map_or(3, one);
    if files.iter().all(|f| one(f) == first) { first } else { 3 }
}

pub(crate) fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    c
}

/// папка данных: настройки, правила, модель фона, ffmpeg
pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    { PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"Programs\AltRing") }
    #[cfg(not(windows))]
    {
        let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))).unwrap_or_else(std::env::temp_dir);
        base.join("altring")
    }
}

pub fn ffmpeg_path() -> Option<PathBuf> { ffmpeg() }

pub(crate) fn ffmpeg() -> Option<PathBuf> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    let own = data_dir().join(r"tools\ffmpeg");
    let mut places = vec![PathBuf::from("ffmpeg"), own.join(r"bin\ffmpeg.exe"), local.join(r"Microsoft\WinGet\Links\ffmpeg.exe"), r"C:\ffmpeg\bin\ffmpeg.exe".into()];
    if let Ok(list) = std::fs::read_dir(own) { places.extend(list.flatten().map(|e| e.path().join(r"bin\ffmpeg.exe"))); }
    places.into_iter().find(|p| quiet(p).arg("-version").output().is_ok())
}

/// тихая установка, если ffmpeg в системе не найден
pub fn ensure_ffmpeg() {
    if ffmpeg().is_none() {
        let _ = quiet("winget").args(["install", "-e", "--id", "Gyan.FFmpeg", "--silent", "--accept-package-agreements", "--accept-source-agreements"]).status();
    }
}

/// секунды из строки "Duration: 00:01:02.50" в выводе ffmpeg
pub fn duration(log: &str) -> Option<f64> {
    let value = log.split("Duration: ").nth(1)?.split(',').next()?;
    value.split(':').try_fold(0.0, |total, part| Some(total * 60.0 + part.parse::<f64>().ok()?))
}

/// пробный кадр на каждый кодек: AV1 останется только там, где карта его умеет
pub fn detect(vendor: Option<usize>) {
    let (Some(v), Some(tool)) = (vendor, ffmpeg()) else { return };
    let works = (0..3).filter(|&c| quiet(&tool).args("-loglevel quiet -f lavfi -i color=s=640x360 -frames:v 1 -c:v".split(' '))
        .arg(format!("{}_{}", ["h264", "hevc", "av1"][c], ENC[v])).args(["-f", "null", "-"]).status().is_ok_and(|s| s.success())).collect();
    let _ = CODECS.set((v, works));
}

pub fn codec_items() -> Vec<Item> {
    let Some((_, works)) = CODECS.get() else { return Vec::new() };
    works.iter().map(|&c| Item { label: ["H.264", "HEVC", "AV1"][c].into(), act: ["h264", "hevc", "av1"][c], sub: Vec::new() }).collect()
}

/// "Heavy" из video-compressor: самое сильное сжатие
const AV1_HEAVY: &str = "-preset p7 -tune uhq -rc vbr -cq 52 -b:v 0 -multipass fullres -rc-lookahead 32 -spatial_aq 1 -temporal_aq 1 -pix_fmt yuv420p -c:a aac -b:a 128k";

fn av1_args() -> Option<String> {
    let (v, _) = CODECS.get()?;
    Some(match v { 0 => format!("-c:v av1_nvenc {AV1_HEAVY}"), 1 => "-c:v av1_amf -quality quality -c:a aac -b:a 128k".into(), _ => "-c:v av1_qsv -global_quality 40 -c:a aac -b:a 128k".into() })
}

/// вес AV1 по пробным двум секундам; без пробы (сбой кодера, нечётный размер) - по среднему сжатию AV1
fn sample(f: &Path) -> Option<u64> {
    let tool = ffmpeg()?;
    let all = seconds(&tool, f)?;
    let out = std::env::temp_dir().join(format!("altring-{}.mp4", std::process::id()));
    let from = if all > 2.0 { all / 3.0 } else { 0.0 };
    let even = "-vf scale=trunc(iw/2)*2:trunc(ih/2)*2";
    let mut variants = vec![format!("{even} {}", av1_args()?)];
    if CODECS.get().is_some_and(|c| c.0 == 0) { variants.push(format!("{even} -c:v av1_nvenc -preset p7 -rc vbr -cq 52 -b:v 0 -pix_fmt yuv420p -c:a aac -b:a 128k")); }
    for opts in variants {
        let _ = std::fs::remove_file(&out);
        let ok = quiet(&tool).args(["-loglevel", "error", "-y", "-ss", &format!("{from:.2}"), "-t", "2", "-i"]).arg(f).args(opts.split(' ')).arg(&out).status().is_ok_and(|s| s.success());
        let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
        let _ = std::fs::remove_file(&out);
        if ok && size > 0 { return Some((size as f64 * all / all.min(2.0)) as u64); }
    }
    Some(target(f.metadata().ok()?.len(), all, 0.3) / 8 * all as u64 / all.max(1.0) as u64 + (all * 16_000.0) as u64)
}

/// склейка без перекодирования: файлы должны быть одного формата
fn join(files: &[PathBuf]) -> Result<(), Box<dyn Error>> {
    let first = files.first().ok_or("пусто")?;
    if files.len() < 2 { return Err("для склейки нужно два файла и больше".into()); }
    let list = std::env::temp_dir().join("altring-join.txt");
    std::fs::write(&list, files.iter().map(|f| format!("file '{}'\n", f.display().to_string().replace('\'', "'\\''"))).collect::<String>())?;
    let ext = first.extension().unwrap_or_default().to_string_lossy();
    let out = free_path(first, "_joined", &ext);
    if !quiet(ffmpeg().ok_or("ffmpeg не найден")?).args(["-loglevel", "error", "-n", "-f", "concat", "-safe", "0", "-i"]).arg(list).args(["-c", "copy"]).arg(&out).status()?.success() {
        let _ = std::fs::remove_file(out);
        return Err("не склеилось: форматы файлов различаются".into());
    }
    Ok(())
}

pub fn seconds(tool: &Path, f: &Path) -> Option<f64> {
    duration(&String::from_utf8_lossy(&quiet(tool).arg("-i").arg(f).output().ok()?.stderr))
}

/// битрейт видео после сжатия: 55% исходного, поэтому файл не может вырасти
pub fn target(size: u64, secs: f64, factor: f64) -> u64 { ((size as f64 * 8.0 / secs.max(0.1) * factor) as u64).saturating_sub(96_000).max(80_000) }

/// ожидаемый вес после действия
pub fn estimate(files: &[PathBuf], act: &str) -> Option<u64> {
    files.iter().map(|f| {
        let size = f.metadata().ok()?.len();
        match act {
            "shrink" => photo::estimate(f, 1.0),
            "75" => photo::estimate(f, 0.75), "50" => photo::estimate(f, 0.5), "25" => photo::estimate(f, 0.25),
            "av1" => sample(f),
            "mb10" => Some(10_000_000), "mb25" => Some(25_000_000), "mb50" => Some(50_000_000),
            "small" => Some((seconds(&ffmpeg()?, f)? * 12_000.0) as u64),
            _ => { let s = seconds(&ffmpeg()?, f)?; Some(((target(size, s, if act == "hevc" { 0.42 } else { 0.55 }) + 96_000) as f64 * s / 8.0) as u64) }
        }
    }).sum()
}

pub fn clipboard(value: &str) -> Result<(), Box<dyn Error>> {
    let mut child = quiet("clip").stdin(Stdio::piped()).spawn()?;
    let bytes: Vec<u8> = std::iter::once(0xFEFF).chain(value.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    child.stdin.take().ok_or("clip")?.write_all(&bytes)?;
    child.wait()?;
    Ok(())
}

/// куда ffmpeg пишет, пока работа не закончена: временная папка; рядом с исходным файлом недоделанного файла не видно
fn staged(out: &Path) -> PathBuf {
    let dir = std::env::temp_dir().join("AltRing");
    let _ = std::fs::create_dir_all(&dir);
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    dir.join(format!("{n}_{}", out.file_name().unwrap_or_default().to_string_lossy()))
}

/// готовый файл переезжает на место (между дисками - копированием)
fn settle_file(tmp: &Path, out: &Path) -> Result<(), Box<dyn Error>> {
    if std::fs::rename(tmp, out).is_ok() { return Ok(()); }
    std::fs::copy(tmp, out)?;
    let _ = std::fs::remove_file(tmp);
    Ok(())
}

/// сколько звуковых дорожек в видео (например, звук системы и микрофон отдельно)
pub fn audio_tracks(f: &Path) -> usize {
    let Some(tool) = ffmpeg_path() else { return 0 };
    let info = String::from_utf8_lossy(&quiet(&tool).arg("-i").arg(f).output().map(|o| o.stderr).unwrap_or_default()).into_owned();
    info.lines().filter(|l| l.trim_start().starts_with("Stream #") && l.contains("Audio:")).count()
}

/// какие потоки брать: первое видео и выбранная дорожка (None - все дорожки по порядку).
/// Без явного выбора ffmpeg берёт дорожку с наибольшим числом каналов (часто микрофон), а плееры - первую
fn stream_maps(track: Option<usize>, count: usize) -> Vec<String> {
    let audio = match track { Some(n) => format!("0:a:{n}"), None => "0:a?".to_string() };
    let mut args: Vec<String> = ["-map", "0:v:0?", "-map", &audio].map(String::from).to_vec();
    // «по умолчанию» отмечается первая дорожка результата, остальные снимаются: плееры слушают отмеченную,
    // а в исходном файле отметка могла стоять на микрофоне
    let out = if track.is_some() { 1 } else { count };
    for i in 0..out { args.extend(["-disposition:a:".to_string() + &i.to_string(), if i == 0 { "default".into() } else { "0".into() }]); }
    args
}

/// размер кадра видео в пикселях (из сведений ffmpeg; с учётом поворота экрана)
pub fn video_size(f: &Path) -> Option<(u32, u32)> {
    let tool = ffmpeg_path()?;
    let info = String::from_utf8_lossy(&quiet(&tool).arg("-i").arg(f).output().ok()?.stderr).into_owned();
    let line = info.lines().find(|l| l.contains("Video:"))?;
    let (w, h) = line.split(|c: char| !(c.is_ascii_digit() || c == 'x')).find_map(|t| {
        let (a, b) = t.split_once('x')?;
        let (a, b) = (a.parse::<u32>().ok()?, b.parse::<u32>().ok()?);
        (a >= 16 && b >= 16).then_some((a, b))
    })?;
    // у снятых на телефон роликов кадр повёрнут меткой: ffmpeg показывает его уже стоящим
    let turned = info.lines().any(|l| l.contains("rotation of") && (l.contains("90") || l.contains("270")));
    Some(if turned { (h, w) } else { (w, h) })
}

fn ff(tool: &Path, input: &Path, opts: &str, out: &Path) -> Result<(), Box<dyn Error>> {
    let total = seconds(tool, input).unwrap_or(0.0);
    let mut c = quiet(tool);
    c.args(["-loglevel", "error", "-n", "-i"]).arg(input);
    // видео сохраняет все дорожки звука в исходном порядке, если вызывающий не выбрал потоки сам
    if kind(&[input.to_path_buf()]) == 1 && !opts.split(' ').any(|o| matches!(o, "-map" | "-vn" | "-an")) { c.args(stream_maps(None, audio_tracks(input))); }
    c.args(opts.split(' '));
    let tmp = staged(out);
    if run_progress(c, &tmp, total)?.success() { return settle_file(&tmp, out); }
    let _ = std::fs::remove_file(&tmp);
    let log = LAST_LOG.with(|l| l.borrow().clone());
    Err(format!("ffmpeg: {}", log.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("ошибка").trim()).into())
}

fn one(f: &Path, act: &str, folder: Option<&Path>) -> Result<(), Box<dyn Error>> {
    let ext = f.extension().unwrap_or_default().to_string_lossy().into_owned();
    match act {
        "jpg" => { convert(f, 0)?; }
        "png" => { convert(f, 1)?; }
        "shrink" => { convert(f, 2)?; }
        "75" => { convert(f, 3)?; }
        "50" => { convert(f, 4)?; }
        "25" => { convert(f, 5)?; }
        "webp" => { image::open(f)?.to_rgba8().save(free_path(f, "", "webp"))?; }
        "term" => { quiet("cmd").args(["/c", "start", "cmd"]).current_dir(if f.is_dir() { f } else { f.parent().ok_or("нет папки")? }).status()?; }
        "split" => {
            let dir = free_path(f, "_parts", "d");
            std::fs::create_dir(&dir)?;
            if !quiet(ffmpeg().ok_or("ffmpeg не найден")?).args(["-loglevel", "error", "-i"]).arg(f).args("-c copy -f segment -segment_time 60 -reset_timestamps 1".split(' '))
                .arg(dir.join(format!("%03d.{ext}"))).status()?.success() { return Err("ошибка ffmpeg".into()); }
        }
        "psplit" => {
            let tool = qpdf()?;
            let dir = free_path(f, "_pages", "d");
            std::fs::create_dir(&dir)?;
            if !quiet(tool).arg(f).arg("--split-pages").arg(dir.join("page-%d.pdf")).status()?.success() { return Err("ошибка qpdf".into()); }
        }
        "pgrev" | "pgodd" | "pgeven" => {
            let range = match act { "pgrev" => "z-1", "pgodd" => "1-z:odd", _ => "1-z:even" };
            if !quiet(qpdf()?).arg(f).args(["--pages", ".", range, "--"]).arg(free_path(f, "_pages", "pdf")).status()?.success() { return Err("ошибка qpdf".into()); }
        }
        "prot" | "pcomp" => {
            let out = free_path(f, if act == "prot" { "_turn" } else { "_small" }, "pdf");
            if act == "pcomp" {
                // свои картинки пережимаются (до ~150 dpi); если не вышло - хотя бы qpdf
                if crate::pdfshrink::shrink(f, &out).is_err() {
                    let mut c = quiet(qpdf()?);
                    c.arg(f).arg(&out).args(["--recompress-flate", "--compression-level=9", "--object-streams=generate"]);
                    if !c.status()?.success() { return Err("ошибка qpdf".into()); }
                }
            } else {
                let mut c = quiet(qpdf()?);
                c.arg(f).arg(&out).arg("--rotate=+90");
                if !c.status()?.success() { return Err("ошибка qpdf".into()); }
            }
            if act == "pcomp" && std::fs::metadata(&out)?.len() >= f.metadata()?.len() { std::fs::remove_file(out)?; return Err("уже сжато".into()); }
        }
        a if a.starts_with("f_") => {
            let mut img = image::open(f)?.to_rgba8();
            let fix = |v: f32| v.clamp(0.0, 255.0) as u8;
            for px in img.pixels_mut() {
                let [r, g, b, al] = px.0;
                let (r, g, b) = (r as f32, g as f32, b as f32);
                let (r, g, b) = match a {
                    "f_bw" => { let y = 0.299 * r + 0.587 * g + 0.114 * b; (y, y, y) }
                    "f_warm" => (r * 1.08 + 8.0, g * 1.02, b * 0.88),
                    "f_cool" => (r * 0.9, g, b * 1.1 + 8.0),
                    "f_sepia" => (0.393 * r + 0.769 * g + 0.189 * b, 0.349 * r + 0.686 * g + 0.168 * b, 0.272 * r + 0.534 * g + 0.131 * b),
                    "f_inv" => (255.0 - r, 255.0 - g, 255.0 - b),
                    "f_con" => ((r - 128.0) * 1.25 + 128.0, (g - 128.0) * 1.25 + 128.0, (b - 128.0) * 1.25 + 128.0),
                    _ => (r * 1.15 + 10.0, g * 1.15 + 10.0, b * 1.15 + 10.0),
                };
                px.0 = [fix(r), fix(g), fix(b), al];
            }
            let out = free_path(f, &format!("_{}", &a[2..]), &ext);
            if matches!(ext.to_lowercase().as_str(), "jpg" | "jpeg") {
                image::DynamicImage::ImageRgba8(img).to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(std::fs::File::create(out)?, 95))?;
            } else { img.save(out)?; }
        }
        "sort" | "sort_date" | "sort_ext" | "sort_rules" => sort(f, act)?,
        "unsort" => unsort(f)?,
        "qr" => qr(f)?,
        "bg" => { crate::bg::remove(f)?; }
        a if a.starts_with("fr") && a.len() == 3 => { framed(f, a[2..].parse().unwrap_or(0))?; }
        "clean" => {
            // пересохранение без EXIF (ни геометки, ни модели камеры) и без читаемых почты, телефонов, номеров карт и машин на самой картинке
            let mut decoder = image::ImageReader::open(f)?.with_guessed_format()?.into_decoder()?;
            let turn = image::ImageDecoder::orientation(&mut decoder)?;
            let mut img = image::DynamicImage::from_decoder(decoder)?;
            img.apply_orientation(turn);
            let mut rgba = img.to_rgba8();
            let ocr = hide_private(&mut rgba);
            let out = free_path(f, "_clean", &ext);
            save_image(image::DynamicImage::ImageRgba8(rgba), &out, &ext)?;
            // метаданные убраны в любом случае; если OCR недоступен, об этом сообщается
            if ocr.is_err() { return Err("Без OCR: только метаданные".into()); }
        }
        "mb10" | "mb25" | "mb50" => {
            let tool = ffmpeg().ok_or("ffmpeg не найден")?;
            let limit: u64 = act[2..].parse::<u64>()? * 1_000_000;
            if f.metadata()?.len() <= limit { return Err("файл уже меньше".into()); }
            let secs = seconds(&tool, f).ok_or("длительность неизвестна")?;
            let rate = ((limit as f64 * 8.0 * 0.95 / secs) as u64).saturating_sub(96_000);
            if rate < 60_000 { return Err("видео слишком длинное для такого размера".into()); }
            let codec = match CODECS.get() { Some((v, w)) if w.contains(&0) => format!("h264_{}", ENC[*v]), _ => "libx264".into() };
            let out = free_path(f, &format!("_{}mb", &act[2..]), "mp4");
            let opts = format!("-vf scale=trunc(iw/2)*2:trunc(ih/2)*2 -c:v {codec} -b:v {rate} -maxrate {rate} -bufsize {} -pix_fmt yuv420p -c:a aac -b:a 96k", rate * 2);
            let mut c = quiet(&tool);
            c.args(["-loglevel", "error", "-n", "-i"]).arg(f).args(stream_maps(None, audio_tracks(f))).args(opts.split(' '));
            let tmp = staged(&out);
            if !run_progress(c, &tmp, secs)?.success() {
                let _ = std::fs::remove_file(&tmp);
                return Err("ошибка ffmpeg".into());
            }
            settle_file(&tmp, &out)?;
        }
        "rot" | "rotl" | "rot180" => {
            let img = image::open(f)?;
            let img = match act { "rot" => img.rotate90(), "rotl" => img.rotate270(), _ => img.rotate180() };
            img.save(free_path(f, "_turn", &ext))?;
        }
        "frames" => {
            let dir = free_path(f, "_frames", "d");
            std::fs::create_dir(&dir)?;
            if !quiet(ffmpeg().ok_or("ffmpeg не найден")?).args(["-loglevel", "error", "-i"]).arg(f).args(["-vf", "fps=1"]).arg(dir.join("%04d.png")).status()?.success() { return Err("ошибка ffmpeg".into()); }
        }
        "zip" => {
            let ok = quiet("tar").arg("-a").arg("-cf").arg(free_path(f, "", "zip")).arg("-C")
                .arg(f.parent().ok_or("нет папки")?).arg(f.file_name().ok_or("нет имени")?).status()?.success();
            if !ok { return Err("ошибка tar".into()); }
        }
        "dup" => { std::fs::copy(f, free_path(f, "_copy", &ext))?; }
        "copyto" | "move" => {
            let to = folder.ok_or("папка не выбрана")?.join(f.file_name().ok_or("нет имени")?);
            if to.exists() { return Err("там уже есть такой файл".into()); }
            if act == "move" && std::fs::rename(f, &to).is_ok() { return Ok(()); }
            std::fs::copy(f, &to)?;
            if act == "move" { std::fs::remove_file(f)?; }
        }
        _ => {
            let tool = ffmpeg().ok_or("ffmpeg не найден")?;
            let audio = kind(&[f.to_path_buf()]) == 2;
            const EVEN: &str = "-vf scale=trunc(iw/2)*2:trunc(ih/2)*2";
            let (suffix, new_ext, opts): (&str, &str, String) = match act {
                "mp4" => ("", "mp4", format!("{EVEN} -c:v libx264 -crf 20 -pix_fmt yuv420p -c:a aac")),
                "gif" => ("", "gif", "-vf fps=12,scale=480:-2".into()),
                "mp3" => ("", "mp3", if audio { format!("{TAGS} -q:a 2") } else { "-vn -q:a 2".into() }),
                "wav" => ("", "wav", "-vn".into()),
                "m4a" => ("", "m4a", if audio { format!("{TAGS} -c:a aac") } else { "-vn -c:a aac".into() }),
                "flac" => ("", "flac", if audio { format!("{TAGS} -c:a flac") } else { "-vn".into() }),
                "small" => ("_small", "mp3", format!("{TAGS} -b:a 96k")),
                "x05" | "x15" | "x2" => {
                    let (rate, pts) = match act { "x05" => (0.5, "2"), "x15" => (1.5, "0.6667"), _ => (2.0, "0.5") };
                    if kind(&[f.to_path_buf()]) == 1 { ("_speed", "mp4", format!("-vf setpts={pts}*PTS,scale=trunc(iw/2)*2:trunc(ih/2)*2 -af atempo={rate} -pix_fmt yuv420p")) }
                    else { ("_speed", "mp3", format!("{TAGS} -af atempo={rate}")) }
                }
                "mute" => ("_mute", "", "-an -c:v copy".into()),
                "norm" => {
                    let filter = "loudnorm";
                    let opts = if !audio { format!("-map 0:v:0? -map 0:a:0? -c:v copy -af {filter}") } else if ext.eq_ignore_ascii_case("mp3") { format!("{TAGS} -af {filter}") } else { format!("-vn -map_metadata 0 -af {filter}") };
                    ("_vol", "", opts)
                }
                "av1" => ("_av1", "mp4", format!("{EVEN} {}", av1_args().ok_or("нет кодера AV1")?)),
                codec => {
                    let (v, _) = CODECS.get().ok_or("нет видеокарты для сжатия")?;
                    let rate = target(f.metadata()?.len(), seconds(&tool, f).ok_or("длительность неизвестна")?, if codec == "hevc" { 0.42 } else { 0.55 });
                    let tag = if codec == "hevc" { " -tag:v hvc1" } else { "" };
                    ("_small", "mp4", format!("{EVEN} -c:v {codec}_{} -b:v {rate} -maxrate {} -bufsize {}{tag} -pix_fmt yuv420p -c:a aac -b:a 96k", ENC[*v], rate * 3 / 2, rate * 3))
                }
            };
            let out = free_path(f, suffix, if new_ext.is_empty() { &ext } else { new_ext });
            // если у карты нет расширенных параметров Heavy, повтор с простыми
            let mut result = ff(&tool, f, &opts, &out);
            if result.is_err() && act == "av1" && CODECS.get().is_some_and(|c| c.0 == 0) {
                result = ff(&tool, f, &format!("{EVEN} -c:v av1_nvenc -preset p7 -rc vbr -cq 52 -b:v 0 -pix_fmt yuv420p -c:a aac -b:a 128k"), &out);
            }
            result?;
        }
    }
    Ok(())
}

fn qpdf() -> Result<PathBuf, Box<dyn Error>> {
    let find = || std::iter::once(PathBuf::from("qpdf"))
        .chain(std::fs::read_dir(std::env::var_os("ProgramFiles").unwrap_or_default()).into_iter().flatten().flatten().map(|e| e.path().join(r"bin\qpdf.exe")))
        .find(|p| quiet(p).arg("--version").output().is_ok_and(|o| o.status.success()));
    if let Some(p) = find() { return Ok(p); }
    let _ = quiet("winget").args(["install", "-e", "--id", "QPDF.QPDF", "--silent", "--accept-package-agreements", "--accept-source-agreements"]).status();
    find().ok_or_else(|| "qpdf не установлен".into())
}

/// "collagh" - в ряд, "collagv" - в столбец, иначе сеткой; пропорции сохраняются
fn collage(files: &[PathBuf], mode: &str) -> Result<(), Box<dyn Error>> {
    use image::imageops::{replace, resize, FilterType::Triangle};
    let imgs = files.iter().map(|f| Ok(image::open(f)?.to_rgb8())).collect::<Result<Vec<_>, Box<dyn Error>>>()?;
    let first = files.first().ok_or("пусто")?;
    let sheet = match mode {
        "collagh" | "collagv" => {
            let row = mode == "collagh";
            // все приводятся к наименьшей высоте (ширине), без пустых полей
            let side = imgs.iter().map(|i| if row { i.height() } else { i.width() }).min().unwrap_or(1);
            let parts: Vec<_> = imgs.iter().map(|i| if row { resize(i, (i.width() as u64 * side as u64 / i.height() as u64) as u32, side, Triangle) }
                else { resize(i, side, (i.height() as u64 * side as u64 / i.width() as u64) as u32, Triangle) }).collect();
            let total: u32 = parts.iter().map(|p| if row { p.width() } else { p.height() }).sum();
            let mut sheet = if row { image::RgbImage::new(total, side) } else { image::RgbImage::new(side, total) };
            let mut at = 0i64;
            for p in &parts {
                if row { replace(&mut sheet, p, at, 0); at += p.width() as i64; } else { replace(&mut sheet, p, 0, at); at += p.height() as i64; }
            }
            sheet
        }
        _ => {
            const CELL: u32 = 800;
            let cols = (imgs.len() as f64).sqrt().ceil().max(1.0) as u32;
            let mut sheet = image::RgbImage::from_pixel(cols * CELL, (imgs.len() as u32).div_ceil(cols) * CELL, image::Rgb([255; 3]));
            for (i, img) in imgs.iter().enumerate() {
                let tile = image::DynamicImage::ImageRgb8(img.clone()).resize(CELL, CELL, Triangle).to_rgb8();
                let (cx, cy) = ((i as u32 % cols) * CELL + (CELL - tile.width()) / 2, (i as u32 / cols) * CELL + (CELL - tile.height()) / 2);
                replace(&mut sheet, &tile, cx as i64, cy as i64);
            }
            sheet
        }
    };
    sheet.save(free_path(first, "_collage", "jpg"))?;
    Ok(())
}

fn pdf_merge(files: &[PathBuf]) -> Result<(), Box<dyn Error>> {
    let first = files.first().ok_or("пусто")?;
    if !quiet(qpdf()?).args(["--empty", "--pages"]).args(files).arg("--").arg(free_path(first, "_merged", "pdf")).status()?.success() { return Err("ошибка qpdf".into()); }
    Ok(())
}

const GROUPS: [(&str, &str); 5] = [("Images", "jpg jpeg png gif bmp webp heic"), ("Video", "mp4 mov mkv avi webm"), ("Audio", "mp3 wav m4a flac ogg"),
    ("Documents", "pdf doc docx xls xlsx ppt pptx txt"), ("Archives", "zip rar 7z")];

/// раскладывает файлы папки по типам; ничего не перезаписывает и запоминает, что куда ушло
/// дата изменения -> "ГГГГ-ММ" (григорианский календарь, без внешних библиотек)
pub fn year_month(secs: u64) -> String {
    let z = (secs / 86400) as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}")
}

const DEFAULT_RULES: &str = "# папка: расширения; слова с ~ ищутся в названии файла\nФото: jpg jpeg png webp heic\nВидео: mp4 mkv mov avi\nДокументы: pdf docx xlsx txt\nСчета: ~счет ~счёт ~invoice\n";

/// правила: "Папка: jpg png ~слово"; первое подходящее выигрывает
pub fn parse_rules(text: &str) -> Vec<(String, Vec<String>)> {
    text.lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| {
        let (folder, list) = l.split_once(':')?;
        let words: Vec<String> = list.split_whitespace().map(|w| w.to_lowercase()).collect();
        (!folder.trim().is_empty() && !words.is_empty()).then(|| (folder.trim().to_string(), words))
    }).collect()
}

fn rules_group(rules: &[(String, Vec<String>)], name: &str, ext: &str) -> Option<String> {
    rules.iter().find(|(_, w)| w.iter().any(|w| match w.strip_prefix('~') { Some(part) => name.contains(part), None => w == ext })).map(|r| r.0.clone())
}

/// файл правил лежит в папке данных; при первом запуске создаётся и открывается в блокноте
fn load_rules() -> Result<Vec<(String, Vec<String>)>, Box<dyn Error>> {
    let path = data_dir().join("rules.txt");
    let Ok(text) = std::fs::read_to_string(&path) else {
        std::fs::create_dir_all(data_dir())?;
        std::fs::write(&path, DEFAULT_RULES)?;
        let _ = quiet("notepad").arg(&path).spawn();
        return Err("Правила созданы, повторите".into());
    };
    Ok(parse_rules(&text))
}

/// mode: sort - по типу, sort_date - по месяцу изменения, sort_ext - по расширению
fn sort(dir: &Path, mode: &str) -> Result<(), Box<dyn Error>> {
    let rules = if mode == "sort_rules" { load_rules()? } else { Vec::new() };
    let path = dir.join(".altring-undo.tsv");
    let _ = quiet("attrib").arg("-h").arg(&path).status();
    let mut log = std::fs::read_to_string(&path).unwrap_or_default();
    for entry in std::fs::read_dir(dir)?.flatten() {
        let from = entry.path();
        if !from.is_file() || from.file_name().is_some_and(|n| n.to_string_lossy().starts_with(".altring")) { continue; }
        let ext = from.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let name = from.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let group = match mode {
            "sort_rules" => rules_group(&rules, &name, &ext),
            "sort_date" => from.metadata().and_then(|m| m.modified()).ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| year_month(d.as_secs())),
            "sort_ext" => (!ext.is_empty()).then(|| ext.to_uppercase()),
            _ => GROUPS.iter().find(|g| g.1.split(' ').any(|e| e == ext)).map(|g| g.0.to_string()),
        };
        let Some(group) = group else { continue };
        std::fs::create_dir_all(dir.join(&group))?;
        let to = free_path(&dir.join(&group).join(from.file_name().ok_or("нет имени")?), "", &ext);
        std::fs::rename(&from, &to)?;
        log += &format!("{}\t{}\n", from.display(), to.display());
        // журнал пишется после каждого файла, чтобы отмена работала и после сбоя
        std::fs::write(&path, &log)?;
    }
    let _ = quiet("attrib").arg("+h").arg(&path).status();
    Ok(())
}

fn unsort(dir: &Path) -> Result<(), Box<dyn Error>> {
    let path = dir.join(".altring-undo.tsv");
    let log = std::fs::read_to_string(&path).map_err(|_| "нечего отменять")?;
    let mut made = Vec::new();
    for line in log.lines() {
        let Some((from, to)) = line.split_once('\t') else { continue };
        if !Path::new(from).exists() { let _ = std::fs::rename(to, from); }
        if let Some(p) = Path::new(to).parent() { made.push(p.to_path_buf()); }
    }
    std::fs::remove_file(path)?;
    // созданные папки удаляются, только если опустели
    for d in made { let _ = std::fs::remove_dir(d); }
    Ok(())
}

/// QR ищется как есть и в негативе, с белой рамкой; rxing читает и узорные коды с логотипом
fn decode_qr(src: &image::GrayImage) -> Option<String> {
    for negative in [false, true] {
        let mut img = src.clone();
        if negative { image::imageops::invert(&mut img); }
        let pad = (img.width().max(img.height()) / 8).max(16);
        let mut canvas = image::GrayImage::from_pixel(img.width() + 2 * pad, img.height() + 2 * pad, image::Luma([255]));
        image::imageops::replace(&mut canvas, &img, pad as i64, pad as i64);
        let (w, h) = (canvas.width(), canvas.height());
        let mut hints: rxing::DecodeHints = rxing::DecodingHintDictionary::from([(rxing::DecodeHintType::TRY_HARDER, rxing::DecodeHintValue::TryHarder(true))]).into();
        if let Ok(found) = rxing::helpers::detect_in_luma_with_hints(canvas.into_raw(), w, h, Some(rxing::BarcodeFormat::QR_CODE), &mut hints) {
            return Some(found.getText().to_string());
        }
    }
    None
}

fn qr(f: &Path) -> Result<(), Box<dyn Error>> {
    clipboard(&decode_qr(&image::open(f)?.to_luma8()).ok_or("QR-код не найден или повреждён")?)
}

/// действия, результат которых может занять место исходного файла (настройка «Заменять оригинал»):
/// только те, где получается файл того же вида и исходный целиком в него перешёл
pub fn replaces(act: &str, kind: usize) -> bool {
    match kind {
        0 => matches!(act, "jpg" | "png" | "webp" | "shrink" | "75" | "50" | "25" | "rot" | "rotl" | "rot180" | "bg" | "clean") || act.starts_with("f_") || act.starts_with("fr"),
        1 => matches!(act, "mp4" | "h264" | "hevc" | "av1" | "mb10" | "mb25" | "mb50" | "x05" | "x15" | "x2" | "mute" | "norm"),
        2 => matches!(act, "mp3" | "wav" | "m4a" | "flac" | "small" | "x05" | "x15" | "x2" | "norm"),
        4 => matches!(act, "prot" | "pcomp" | "pgrev"),
        _ => false,
    }
}

/// «Сохранить» с заменой: результат получает имя исходного, прежний файл уходит в корзину (recycle).
/// Убирается прежний файл только после того, как новый уже стоит на месте, поэтому ни на одном шаге файл не пропадает.
/// Возвращает, где теперь результат и ушёл ли прежний файл в корзину
pub fn replace(original: &Path, out: &Path, recycle: impl FnOnce(&Path) -> bool) -> (PathBuf, bool) {
    let ready = out != original && out.metadata().is_ok_and(|m| m.is_file() && m.len() > 0);
    if !ready { return (out.to_path_buf(), false); }
    let ext = out.extension().unwrap_or_default();
    if !original.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
        // другое расширение - другое имя: прежний файл не мешает
        let target = original.with_extension(ext);
        let now = if !target.exists() && std::fs::rename(out, &target).is_ok() { target } else { out.to_path_buf() };
        return (now, recycle(original));
    }
    // то же имя: прежний файл отходит в сторону под пометкой и в корзине лежит под ней же
    let old = crate::photo::free_path(original, " (прежний)", &original.extension().unwrap_or_default().to_string_lossy());
    if std::fs::rename(original, &old).is_err() { return (out.to_path_buf(), false); }
    if std::fs::rename(out, original).is_err() {
        let _ = std::fs::rename(&old, original);
        return (out.to_path_buf(), false);
    }
    (original.to_path_buf(), recycle(&old))
}

/// ffmpeg для модулей: параметры уже проверены в modules::check_args
pub fn run_module_ffmpeg(args: &[String]) -> Result<(), String> {
    let tool = ffmpeg().ok_or("ffmpeg")?;
    let out = quiet(tool).args(["-loglevel", "error", "-nostdin", "-n"]).args(args).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("ffmpeg").to_string()) }
}

/// прослушивание в окне модуля: с места from через фильтр chain (пустой - без изменений)
pub fn preview_audio(f: &Path, from: f64, chain: &str) -> std::io::Result<std::process::Child> {
    let mut c = quiet(player().ok_or_else(|| std::io::Error::other("ffmpeg"))?);
    c.args(["-loglevel", "quiet", "-nodisp", "-vn", "-autoexit", "-ss"]).arg(format!("{from:.3}"));
    if !chain.is_empty() { c.args(["-af", chain]); }
    let child = c.arg(f).spawn()?;
    tie(&child);
    Ok(child)
}

/// звук файла в одну дорожку для спектра (не длиннее 6 минут)
pub fn decode_mono(f: &Path, rate: u32) -> Vec<i16> {
    let Some(tool) = ffmpeg() else { return Vec::new() };
    let out = quiet(tool).args(["-loglevel", "quiet", "-nostdin", "-t", "360", "-i"]).arg(f).args(["-vn", "-ac", "1", "-ar", &rate.to_string(), "-f", "s16le", "-"]).output();
    out.map(|o| o.stdout.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()).unwrap_or_default()
}

pub fn has_undo(dir: &Path) -> bool { dir.join(".altring-undo.tsv").exists() }

pub fn run(files: &[PathBuf], act: &str, folder: Option<&Path>) -> Vec<(String, String)> {
    let all = |e: Box<dyn Error>| vec![(String::new(), e.to_string())];
    let done = match act {
        "path" => clipboard(&files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join("\r\n")),
        "name" => clipboard(&files.iter().filter_map(|f| f.file_name()).map(|n| n.to_string_lossy()).collect::<Vec<_>>().join("\r\n")),
        "join" => join(files),
        "collage" | "collagh" | "collagv" => collage(files, act),
        "merge" => pdf_merge(files),
        "pdf" => files.first().ok_or("пусто".into()).and_then(|f| photo::pdf(files, &free_path(f, "", "pdf"))),
        _ => return files.iter().filter_map(|f| one(f, act, folder).err()
            .map(|e| (f.file_name().unwrap_or_default().to_string_lossy().into_owned(), e.to_string()))).collect(),
    };
    done.err().map(all).unwrap_or_default()
}


// ---------- мини-редактор: данные для окна и сохранение ----------

/// кадр видео на момент t, ширина не больше width
pub fn frame(f: &Path, t: f64, width: u32) -> Option<image::RgbaImage> {
    let o = quiet(ffmpeg()?).args(["-loglevel", "error", "-ss"]).arg(format!("{t:.3}")).arg("-i").arg(f)
        .args(["-frames:v", "1", "-an", "-vf"]).arg(format!("scale='min({width},iw)':-2")).args(["-f", "image2pipe", "-c:v", "png", "-"]).output().ok()?;
    image::load_from_memory(&o.stdout).ok().map(|i| i.to_rgba8())
}

/// огибающая громкости: n столбцов от 0 до 1
pub fn peaks(f: &Path, n: usize) -> Vec<f32> { peaks_of(f, n, true) }

/// настоящая громкость (1.0 = 0 дБFS) - для измерителя
pub fn peaks_abs(f: &Path, n: usize) -> Vec<f32> { peaks_of(f, n, false) }

fn peaks_of(f: &Path, n: usize, norm: bool) -> Vec<f32> {
    let Some(tool) = ffmpeg() else { return Vec::new() };
    let Ok(o) = quiet(tool).args(["-loglevel", "error", "-i"]).arg(f).args(["-vn", "-ac", "1", "-ar", "4000", "-f", "s16le", "-"]).output() else { return Vec::new() };
    bucket(&o.stdout, n, norm)
}

pub fn bucket(raw: &[u8], n: usize, norm: bool) -> Vec<f32> {
    let s: Vec<i16> = raw.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    if s.is_empty() || n == 0 { return Vec::new(); }
    let mut v: Vec<f32> = (0..n).map(|i| {
        let a = i * s.len() / n;
        let b = ((i + 1) * s.len() / n).max(a + 1).min(s.len());
        s[a.min(s.len() - 1)..b].iter().map(|x| (*x as i32).abs() as f32).fold(0.0, f32::max) / 32768.0
    }).collect();
    if norm {
        let top = v.iter().cloned().fold(0.0, f32::max).max(0.01);
        v.iter_mut().for_each(|x| *x /= top);
    }
    v
}

fn player() -> Option<PathBuf> {
    let tool = ffmpeg()?;
    Some(match tool.parent().filter(|p| !p.as_os_str().is_empty()) { Some(p) => p.join("ffplay.exe"), None => PathBuf::from("ffplay") })
}

/// процессы проигрывания привязаны к AltRing: если его завершить (даже через диспетчер задач), Windows закроет и их
#[cfg(windows)]
fn tie(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::*;
    static JOB_OBJECT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let job = *JOB_OBJECT.get_or_init(|| unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), std::mem::size_of_val(&info) as u32);
        job as usize
    });
    unsafe { AssignProcessToJobObject(job as _, child.as_raw_handle() as _); }
}
#[cfg(not(windows))]
fn tie(_: &std::process::Child) {}

/// все дорожки фрагмента, сведённые в один поток wav (ffplay сам играет только одну дорожку)
fn mix_args(f: &Path, start: f64, len: f64, db: Option<f32>, tracks: usize) -> Vec<std::ffi::OsString> {
    let inputs: String = (0..tracks).map(|i| format!("[0:a:{i}]")).collect();
    let gain = db.map_or(String::new(), |db| format!(",volume={db:.1}dB"));
    let mut a: Vec<std::ffi::OsString> = ["-loglevel", "quiet", "-ss"].map(Into::into).into();
    a.extend([format!("{start:.3}").into(), "-t".into(), format!("{len:.3}").into(), "-i".into(), f.into()]);
    a.extend(["-filter_complex".into(), format!("{inputs}amix=inputs={tracks}:normalize=0{gain}[a]").into()]);
    a.extend(["-map", "[a]", "-f", "wav", "-"].map(Into::into));
    a
}

/// звук фрагмента без окна (ffplay из пакета ffmpeg); db - громкость для предпросмотра;
/// track None при нескольких дорожках - все сразу
pub fn play_audio(f: &Path, start: f64, len: f64, db: Option<f32>, track: Option<usize>, tracks: usize) -> std::io::Result<std::process::Child> {
    let missing = || std::io::Error::other("ffmpeg");
    let mut c = quiet(player().ok_or_else(missing)?);
    c.args(["-loglevel", "quiet", "-nodisp", "-vn", "-autoexit"]);
    if track.is_none() && tracks > 1 {
        let mut mixer = quiet(ffmpeg().ok_or_else(missing)?).args(mix_args(f, start, len, db, tracks)).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        tie(&mixer);
        // смеситель завершается сам, когда проигрыватель закрыт и поток некуда писать
        let pipe = mixer.stdout.take().ok_or_else(missing)?;
        let child = c.args(["-i", "-"]).stdin(Stdio::from(pipe)).spawn()?;
        tie(&child);
        return Ok(child);
    }
    c.arg("-ast").arg(format!("a:{}", track.unwrap_or(0))).arg("-ss").arg(format!("{start:.3}")).arg("-t").arg(format!("{len:.3}"));
    if let Some(db) = db { c.arg("-af").arg(format!("volume={db:.1}dB")); }
    let child = c.arg(f).spawn()?;
    tie(&child);
    Ok(child)
}

/// кадры фрагмента в реальном времени: сырой RGBA w x h, 24 кадра в секунду, читать из stdout
pub fn play_frames(f: &Path, start: f64, len: f64, w: u32, h: u32) -> std::io::Result<std::process::Child> {
    let mut c = quiet(ffmpeg().ok_or_else(|| std::io::Error::other("ffmpeg"))?);
    c.args(["-loglevel", "error", "-re", "-ss"]).arg(format!("{start:.3}")).arg("-i").arg(f).arg("-t").arg(format!("{len:.3}"))
        .args(["-an", "-vf"]).arg(format!("fps=24,scale={w}:{h}")).args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .stdout(Stdio::piped()).stderr(Stdio::null()).spawn().inspect(tie)
}

fn run_ff(mut c: Command, out: &Path) -> Result<(), Box<dyn Error>> {
    let tmp = staged(out);
    let o = c.arg(&tmp).output()?;
    if o.status.success() { return settle_file(&tmp, out); }
    let _ = std::fs::remove_file(&tmp);
    let log = String::from_utf8_lossy(&o.stderr);
    Err(format!("ffmpeg: {}", log.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("ошибка").trim()).into())
}

/// фрагмент [start, end]: видео перекодируется (точное попадание в кадр), звук копируется без потерь
pub fn cut(f: &Path, start: f64, end: f64, track: Option<usize>) -> Result<PathBuf, Box<dyn Error>> {
    let tool = ffmpeg().ok_or("ffmpeg не найден")?;
    let ext = f.extension().unwrap_or_default().to_string_lossy().into_owned();
    let audio = kind(&[f.to_path_buf()]) == 2;
    let out = free_path(f, "_cut", if audio { &ext } else { "mp4" });
    let variants: Vec<Vec<&str>> = if audio { vec![vec!["-map", "0", "-c", "copy"], vec!["-vn", "-map_metadata", "0", "-c", "copy"]] }
        else { vec![vec!["-c:v", "libx264", "-crf", "18", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k"]] };
    let mut result = Ok(());
    for v in variants {
        let mut c = quiet(&tool);
        c.args(["-loglevel", "error", "-n", "-ss"]).arg(format!("{start:.3}")).arg("-i").arg(f).arg("-t").arg(format!("{:.3}", end - start));
        if !audio { c.args(stream_maps(track, audio_tracks(f))); }
        c.args(v);
        result = run_ff(c, &out);
        if result.is_ok() { break; }
    }
    result.map(|_| out)
}

/// громкость в дБ (редактор громкости)
pub fn volume(f: &Path, db: f32) -> Result<PathBuf, Box<dyn Error>> {
    let tool = ffmpeg().ok_or("ffmpeg не найден")?;
    let ext = f.extension().unwrap_or_default().to_string_lossy().into_owned();
    let out = free_path(f, "_vol", &ext);
    let filter = format!("volume={db:.1}dB");
    let opts = if kind(&[f.to_path_buf()]) != 2 { format!("-c:v copy -af {filter}") } else if ext.eq_ignore_ascii_case("mp3") { format!("{TAGS} -af {filter}") } else { format!("-vn -map_metadata 0 -af {filter}") };
    ff(&tool, f, &opts, &out)?;
    Ok(out)
}

/// пометки поверх фото: сохраняется в полном разрешении
pub fn mark(f: &Path, marks: &[crate::editor::Mark]) -> Result<PathBuf, Box<dyn Error>> {
    let ext = f.extension().unwrap_or_default().to_string_lossy().into_owned();
    let img = crate::editor::export_marks(photo::open_oriented(f)?, marks).ok_or("не удалось нарисовать")?;
    let out = free_path(f, "_mark", &ext);
    save_image(img, &out, &ext)?;
    Ok(out)
}

/// закрывает мозаикой личные данные, найденные OCR Windows
fn hide_private(img: &mut image::RgbaImage) -> Result<usize, String> {
    #[cfg(windows)]
    {
        let found = crate::privacy::sensitive(&crate::winrt::ocr(img)?);
        for r in &found { crate::privacy::pixelate(img, *r); }
        Ok(found.len())
    }
    #[cfg(not(windows))]
    { let _ = img; Err("нет OCR".into()) }
}

/// подпись PDF: штрихи пера из редактора ложатся на страницы
pub fn sign(f: &Path, marks: &[crate::editor::Mark]) -> Result<PathBuf, Box<dyn Error>> {
    let strokes: Vec<crate::pdfsign::Stroke> = marks.iter().map(|m| crate::pdfsign::Stroke { page: m.page as u32, color: m.color, pts: m.pts.clone() }).collect();
    let out = free_path(f, "_signed", "pdf");
    crate::pdfsign::stamp(f, &out, &strokes)?;
    Ok(out)
}

fn save_image(img: image::DynamicImage, out: &Path, ext: &str) -> Result<(), Box<dyn Error>> {
    if matches!(ext.to_lowercase().as_str(), "jpg" | "jpeg") {
        img.to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(std::fs::File::create(out)?, 95))?;
    } else { img.save(out)?; }
    Ok(())
}

/// рамка r = [x, y, w, h] в долях кадра (0..1); rot - поворот кадра четвертями по часовой, рамка задана уже на повёрнутом кадре
pub fn crop(f: &Path, r: [f32; 4], rot: u8, track: Option<usize>) -> Result<PathBuf, Box<dyn Error>> {
    let rot = rot % 4;
    if kind(&[f.to_path_buf()]) == 1 {
        let tool = ffmpeg().ok_or("ffmpeg не найден")?;
        let out = free_path(f, "_crop", "mp4");
        let even = |v: f32, side: &str| format!("trunc({side}*{v:.5}/2)*2");
        let turn = match rot { 1 => "transpose=1,", 2 => "transpose=1,transpose=1,", 3 => "transpose=2,", _ => "" };
        let filter = format!("{turn}crop={}:{}:{}:{}", even(r[2], "iw"), even(r[3], "ih"), even(r[0], "iw"), even(r[1], "ih"));
        let mut c = quiet(tool);
        c.args(["-loglevel", "error", "-n", "-i"]).arg(f).args(stream_maps(track, audio_tracks(f))).args(["-vf", &filter, "-c:v", "libx264", "-crf", "18", "-preset", "fast", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "160k"]);
        run_ff(c, &out)?;
        Ok(out)
    } else {
        let ext = f.extension().unwrap_or_default().to_string_lossy().into_owned();
        let mut img = photo::open_oriented(f)?;
        for _ in 0..rot { img = img.rotate90(); }
        let (iw, ih) = (img.width(), img.height());
        let (x, y) = (((r[0] * iw as f32).round() as u32).min(iw - 1), ((r[1] * ih as f32).round() as u32).min(ih - 1));
        let (w, h) = (((r[2] * iw as f32).round() as u32).clamp(1, iw - x), ((r[3] * ih as f32).round() as u32).clamp(1, ih - y));
        let out = free_path(f, "_crop", &ext);
        save_image(img.crop_imm(x, y, w, h), &out, &ext)?;
        Ok(out)
    }
}

/// стили рамки: два цвета градиента по диагонали и тёмная ли подложка
pub const FRAMES: [([u8; 3], [u8; 3]); 6] = [
    ([92, 70, 255], [214, 40, 190]), ([255, 138, 72], [226, 44, 112]), ([22, 132, 255], [20, 206, 190]),
    ([58, 196, 140], [190, 232, 92]), ([58, 60, 70], [18, 18, 24]), ([240, 240, 248], [200, 212, 236])];

/// картинка на градиентной подложке: поля, скруглённые углы, мягкая тень (как скриншот для публикации)
pub fn framed(f: &Path, style: usize) -> Result<PathBuf, Box<dyn Error>> {
    use tiny_skia::*;
    let (c1, c2) = FRAMES[style.min(FRAMES.len() - 1)];
    let img = photo::open_oriented(f)?.to_rgba8();
    let (iw, ih) = (img.width(), img.height());
    let pad = ((iw.max(ih) as f32 * 0.07).round() as u32).clamp(24, 400);
    let (w, h) = (iw + 2 * pad, ih + 2 * pad);
    let radius = (iw.min(ih) as f32 * 0.035).clamp(6.0, 60.0);
    let mut canvas = Pixmap::new(w, h).ok_or("картинка слишком большая")?;
    // подложка
    let mut bg = Paint::default();
    bg.shader = LinearGradient::new(Point::from_xy(0.0, 0.0), Point::from_xy(w as f32, h as f32),
        vec![GradientStop::new(0.0, Color::from_rgba8(c1[0], c1[1], c1[2], 255)), GradientStop::new(1.0, Color::from_rgba8(c2[0], c2[1], c2[2], 255))],
        SpreadMode::Pad, Transform::identity()).ok_or("градиент")?;
    canvas.fill_rect(Rect::from_xywh(0.0, 0.0, w as f32, h as f32).ok_or("размер")?, &bg, Transform::identity(), None);
    let round = |x: f32, y: f32, rw: f32, rh: f32| -> Option<Path> {
        let k = radius * 0.5523;
        let mut b = PathBuilder::new();
        b.move_to(x + radius, y); b.line_to(x + rw - radius, y);
        b.cubic_to(x + rw - radius + k, y, x + rw, y + radius - k, x + rw, y + radius); b.line_to(x + rw, y + rh - radius);
        b.cubic_to(x + rw, y + rh - radius + k, x + rw - radius + k, y + rh, x + rw - radius, y + rh); b.line_to(x + radius, y + rh);
        b.cubic_to(x + radius - k, y + rh, x, y + rh - radius + k, x, y + rh - radius); b.line_to(x, y + radius);
        b.cubic_to(x, y + radius - k, x + radius - k, y, x + radius, y);
        b.close();
        b.finish()
    };
    // тень: тёмная плашка, размытая и сдвинутая вниз
    let dark = style != 4;
    let mut shadow = Pixmap::new(w, h).ok_or("тень")?;
    let mut sp = Paint::default();
    sp.set_color_rgba8(0, 0, 0, if dark { 120 } else { 200 });
    sp.anti_alias = true;
    if let Some(p) = round(pad as f32, pad as f32 + pad as f32 * 0.18, iw as f32, ih as f32) { shadow.fill_path(&p, &sp, FillRule::Winding, Transform::identity(), None); }
    let mut sh = image::RgbaImage::new(w, h);
    for (to, from) in sh.pixels_mut().zip(shadow.pixels()) { let c = from.demultiply(); *to = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]); }
    let blurred = image::imageops::blur(&sh, pad as f32 * 0.35);
    let mut shadow = Pixmap::new(w, h).ok_or("тень")?;
    for (to, from) in shadow.pixels_mut().iter_mut().zip(blurred.pixels()) { *to = ColorU8::from_rgba(from[0], from[1], from[2], from[3]).premultiply(); }
    canvas.draw_pixmap(0, 0, shadow.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    // картинка в скруглённой рамке
    let mut shot = Pixmap::new(iw, ih).ok_or("картинка")?;
    for (to, from) in shot.pixels_mut().iter_mut().zip(img.pixels()) { *to = ColorU8::from_rgba(from[0], from[1], from[2], from[3]).premultiply(); }
    let mut mask = Mask::new(w, h).ok_or("маска")?;
    if let Some(p) = round(pad as f32, pad as f32, iw as f32, ih as f32) { mask.fill_path(&p, FillRule::Winding, true, Transform::identity()); }
    canvas.draw_pixmap(pad as i32, pad as i32, shot.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(&mask));
    let mut out_img = image::RgbaImage::new(w, h);
    for (to, from) in out_img.pixels_mut().zip(canvas.pixels()) { let c = from.demultiply(); *to = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]); }
    let out = free_path(f, "_frame", "png");
    out_img.save(&out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {

    #[test]
    fn first_audio_track_is_default_and_choice_is_kept() {
        let Some(tool) = super::ffmpeg() else { return };
        let dir = std::env::temp_dir().join("altring_tracks");
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("two.mp4");
        let _ = std::fs::remove_file(&src);
        // дорожка 1 моно (система), дорожка 2 стерео (микрофон): ffmpeg без указаний взял бы стерео
        let made = super::quiet(&tool).args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=160x120:rate=10:duration=2", "-f", "lavfi", "-i", "sine=f=440:duration=2", "-f", "lavfi", "-i", "sine=f=880:duration=2",
            "-map", "0", "-map", "1", "-map", "2", "-ac:a:1", "2", "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-c:a", "aac"]).arg(&src).status().is_ok_and(|s| s.success());
        if !made { return; }
        assert_eq!(super::audio_tracks(&src), 2);
        let layout = |f: &std::path::Path| -> String {
            let info = String::from_utf8_lossy(&super::quiet(&tool).arg("-i").arg(f).output().unwrap().stderr).into_owned();
            info.lines().filter(|l| l.contains("Audio:")).map(|l| if l.contains("mono") { "mono" } else { "stereo" }).collect::<Vec<_>>().join(",")
        };
        let first = super::cut(&src, 0.0, 1.0, Some(0)).unwrap();
        assert_eq!(layout(&first), "mono", "выбрана первая дорожка");
        let second = super::cut(&src, 0.0, 1.0, Some(1)).unwrap();
        assert_eq!(layout(&second), "stereo");
        let all = super::cut(&src, 0.0, 1.0, None).unwrap();
        assert_eq!(layout(&all), "mono,stereo", "все дорожки в исходном порядке");
        // отметка «по умолчанию»: у результата стоит на первой дорожке, даже если в исходнике была на второй
        let defaults = |f: &std::path::Path| -> Vec<bool> {
            let info = String::from_utf8_lossy(&super::quiet(&tool).arg("-i").arg(f).output().unwrap().stderr).into_owned();
            info.lines().filter(|l| l.contains("Audio:")).map(|l| l.contains("(default)")).collect()
        };
        let flagged = dir.join("flagged.mp4");
        let _ = std::fs::remove_file(&flagged);
        let ok = super::quiet(&tool).args(["-loglevel", "error", "-y", "-i"]).arg(&src).args(["-map", "0", "-c", "copy", "-disposition:a:0", "0", "-disposition:a:1", "default"]).arg(&flagged).status().is_ok_and(|s| s.success());
        if ok {
            assert_eq!(defaults(&flagged), vec![false, true], "в исходнике по умолчанию вторая");
            let fixed = super::cut(&flagged, 0.0, 1.0, None).unwrap();
            assert_eq!(defaults(&fixed), vec![true, false], "в результате первая");
            let _ = std::fs::remove_file(fixed);
        }
        let _ = std::fs::remove_file(&flagged);
        let cropped = super::crop(&src, [0.0, 0.0, 0.5, 0.5], 0, Some(0)).unwrap();
        assert_eq!(layout(&cropped), "mono");
        assert_eq!(super::video_size(&src), Some((160, 120)));
        for f in [first, second, all, cropped] { let _ = std::fs::remove_file(f); }
    }


    #[test]
    fn eta_does_not_jump_up() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut e = super::Eta::new(100.0, t0);
        assert_eq!(e.show(300.0, at(1)).round(), 99.0, "слишком рано для пересчёта: просто идёт отсчёт");
        assert_eq!(e.show(300.0, at(2)).round(), 98.0, "первый рост игнорируется");
        assert_eq!(e.show(300.0, at(4)).round(), 96.0, "второй тоже");
        assert_eq!(e.show(300.0, at(6)), 300.0, "третий подряд принят");
        assert_eq!(e.show(40.0, at(8)), 40.0, "уменьшение принимается сразу");
        let mut e = super::Eta::new(100.0, t0);
        e.show(300.0, at(2)); e.show(300.0, at(4));
        assert_eq!(e.show(50.0, at(6)), 50.0, "рост прерван снижением");
        assert_eq!(e.show(400.0, at(8)).round(), 48.0, "счёт ростов начат заново");
    }


    #[test]
    fn crop_with_rotation_turns_clockwise() {
        let dir = std::env::temp_dir().join("altring_rot");
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("lr.png");
        // слева красный, справа синий
        image::RgbaImage::from_fn(8, 4, |x, _| if x < 4 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 255, 255]) }).save(&f).unwrap();
        let out = super::crop(&f, [0.0, 0.0, 1.0, 1.0], 1, None).unwrap();
        let img = image::open(&out).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (4, 8));
        assert_eq!(img.get_pixel(1, 0).0[0], 255, "левая половина после поворота вверху");
        assert_eq!(img.get_pixel(1, 7).0[2], 255);
        let _ = std::fs::remove_file(out);
    }

    #[test]
    fn framed_puts_picture_on_gradient() {
        let src = std::path::Path::new("/home/claude/model/toothless.png");
        if !src.exists() { return; }
        let dir = std::env::temp_dir().join("altring_frame");
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("shot.png");
        std::fs::copy(src, &f).unwrap();
        for style in 0..6 {
            let out = super::framed(&f, style).unwrap();
            let img = image::open(&out).unwrap().to_rgba8();
            let (w, h) = img.dimensions();
            assert!(w > 715 && h > 649);
            assert_eq!(img.get_pixel(2, 2).0[3], 255, "подложка непрозрачная");
            assert_ne!(img.get_pixel(2, 2).0, img.get_pixel(w - 3, h - 3).0, "градиент меняется по диагонали");
            if style == 0 { img.save("/tmp/frame_preview.png").unwrap(); }
            let _ = std::fs::remove_file(out);
        }
    }

    #[test]
    fn progress_is_reported_by_ffmpeg() {
        super::report(0.4); // без номера работы ничего не записывается
        super::JOB.with(|j| j.set(4242));
        super::report(0.5);
        assert_eq!(super::progress(4242).map(|p| p.0), Some(0.5));
        super::finish(4242);
        assert!(super::progress(4242).is_none());
        let Some(tool) = super::ffmpeg() else { return };
        let dir = std::env::temp_dir().join("altring_prog");
        let _ = std::fs::create_dir_all(&dir);
        let (src, out) = (dir.join("in.mp4"), dir.join("out.mp4"));
        let _ = std::fs::remove_file(&out);
        if !super::quiet(&tool).args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=25:duration=3", "-pix_fmt", "yuv420p"]).arg(&src).status().is_ok_and(|s| s.success()) { return; }
        super::JOB.with(|j| j.set(4343));
        super::ff(&tool, &src, "-c:v libx264 -preset ultrafast", &out).unwrap();
        let done = super::progress(4343).map(|p| p.0).unwrap();
        assert!(done > 0.9, "ход работы дошёл до конца: {done}");
        super::finish(4343);
    }

    #[test]
    fn rules() {
        let r = super::parse_rules(super::DEFAULT_RULES);
        assert_eq!(super::rules_group(&r, "a.png", "png").as_deref(), Some("Фото"));
        assert_eq!(super::rules_group(&r, "счёт 5.dat", "dat").as_deref(), Some("Счета"));
        assert_eq!(super::rules_group(&r, "x.zzz", "zzz"), None);
    }

    #[test]
    fn dates() {
        assert_eq!(super::year_month(0), "1970-01");
        assert_eq!(super::year_month(1_735_689_600), "2025-01");
        assert_eq!(super::year_month(1_709_251_199), "2024-02");
    }

    #[test]
    fn peaks_are_normalized() {
        let raw: Vec<u8> = [0i16, 1000, -16000, 200].iter().flat_map(|v| v.to_le_bytes()).collect();
        let p = super::bucket(&raw, 2, true);
        assert_eq!(p.len(), 2);
        assert!((p[1] - 1.0).abs() < 1e-6 && p[0] < 0.1);
    }
    #[test]
    fn never_grows() {
        assert_eq!(super::duration("  Duration: 00:01:02.50, start"), Some(62.5));
        let rate = super::target(1_200_000, 10.0, 0.55);
        assert!((rate + 96_000) * 10 / 8 < 1_200_000);
    }
}

#[cfg(test)]
mod folder_tests {
    #[test]
    fn reads_styled_qr_with_logo() {
        let img = image::open(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/qr-styled.png")).unwrap().to_luma8();
        assert_eq!(super::decode_qr(&img).as_deref(), Some("https://t.me/RoKrz"));
    }

    #[test]
    fn reads_small_negative_qr() {
        let code = qrcode::QrCode::new(b"https://example.com/altring").unwrap();
        let mut img = code.render::<image::Luma<u8>>().module_dimensions(2, 2).quiet_zone(false).build();
        image::imageops::invert(&mut img);
        assert_eq!(super::decode_qr(&img).as_deref(), Some("https://example.com/altring"));
    }

    #[test]
    fn sort_and_undo() {
        let dir = std::env::temp_dir().join("altring_sort");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["a.jpg", "b.pdf", "c.xyz"] { std::fs::write(dir.join(f), "x").unwrap(); }
        super::sort(&dir, "sort").unwrap();
        assert!(dir.join("Images/a.jpg").exists() && dir.join("c.xyz").exists());
        assert!(super::has_undo(&dir));
        super::unsort(&dir).unwrap();
        assert!(dir.join("a.jpg").exists() && dir.join("b.pdf").exists() && !dir.join("Images").exists());
    }
}

#[cfg(test)]
mod replace_and_mix_tests {
    use super::*;

    #[test]
    fn replace_never_leaves_the_folder_without_the_result() {
        let dir = std::env::temp_dir().join(format!("altring_replace_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, out, old) = (dir.join("a.jpg"), dir.join("a_crop.jpg"), dir.join("a (прежний).jpg"));
        let fresh = || { std::fs::write(&a, "old").unwrap(); std::fs::write(&out, "new").unwrap(); let _ = std::fs::remove_file(&old); };
        fresh();
        // в момент удаления новый файл уже стоит под именем исходного
        let done = replace(&a, &out, |f| { assert_eq!((f, std::fs::read_to_string(&a).unwrap().as_str()), (old.as_path(), "new")); std::fs::remove_file(f).is_ok() });
        assert_eq!(done, (a.clone(), true));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        fresh();
        assert_eq!(replace(&a, &out, |_| false), (a.clone(), false));
        assert_eq!((std::fs::read_to_string(&a).unwrap(), std::fs::read_to_string(&old).unwrap()), ("new".into(), "old".into()));
        let png = dir.join("a_turn.png");
        std::fs::write(&png, "png").unwrap();
        assert_eq!(replace(&a, &png, |f| std::fs::remove_file(f).is_ok()), (dir.join("a.png"), true));
        assert!(!replace(&a, &dir.join("missing.jpg"), |_| panic!("нечего ставить на место - удалять нельзя")).1);
        let _ = std::fs::remove_dir_all(dir);
        assert!(replaces("shrink", 0) && replaces("mp4", 1) && !replaces("mp3", 1) && !replaces("gif", 1) && !replaces("split", 1) && !replaces("merge", 4));
    }

    #[test]
    fn two_tracks_are_heard_together() {
        let Some(tool) = ffmpeg() else { return };
        let f = std::env::temp_dir().join(format!("altring_mix_{}.mp4", std::process::id()));
        let ok = Command::new(&tool).args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "sine=f=400:d=2", "-f", "lavfi", "-i", "sine=f=3000:d=2", "-map", "0:a", "-map", "1:a", "-c:a", "aac"]).arg(&f).status().unwrap().success();
        assert!(ok);
        let out = Command::new(&tool).args(mix_args(&f, 0.5, 1.0, None, 2)).output().unwrap();
        assert!(out.status.success() && out.stdout.len() > 80_000, "{}", out.stdout.len());
        // в сведённом звуке слышны оба тона: уровень выше, чем у одной дорожки
        let rms = |b: &[u8]| { let v: Vec<f64> = b[100..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f64).collect(); (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt() };
        let one = Command::new(&tool).args(["-loglevel", "quiet", "-ss", "0.5", "-t", "1", "-i"]).arg(&f).args(["-map", "0:a:0", "-f", "wav", "-"]).output().unwrap();
        assert!(rms(&out.stdout) > rms(&one.stdout) * 1.25);
        let _ = std::fs::remove_file(f);
    }
}
