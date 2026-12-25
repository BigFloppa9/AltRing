//! Модули: один файл .lua в папке modules. Код идёт в песочнице: без файлов, сети и запуска программ,
//! наружу выходят только ffmpeg (с проверкой параметров), output и notify
use crate::{items::{t, Item}, media, photo};
use mlua::{Function, Lua, LuaOptions, MultiValue, StdLib, Table, Value, Variadic};
use std::{cell::RefCell, path::{Path, PathBuf}, rc::Rc, sync::Mutex, time::Instant};

pub const TEMPLATE: &str = include_str!("../examples/modules/template.lua");

/// элемент окна модуля
#[derive(Clone, Debug)]
pub struct Control { pub id: String, pub kind: String, pub title: String, pub min: f32, pub max: f32, pub value: f32, pub options: Vec<String>,
    /// частота полосы: такие band рисуются одним графиком
    pub hz: f32 }

#[derive(Clone, Debug)]
pub struct Button { pub id: String, pub title: String, pub icon: &'static str, pub files: Vec<String>, pub window: Vec<Control>,
    /// имя функции модуля, дающей фильтр звука для прослушивания; пусто - без прослушивания
    pub preview: String }

#[derive(Clone, Debug, Default)]
pub struct Module {
    pub file: PathBuf, pub name: String, pub author: String, pub version: String, pub needs: String, pub description: String, pub on: bool,
    pub buttons: Vec<Button>, pub hide: Vec<String>, pub rename: Vec<(String, String)>, pub first: Vec<String>, pub accent: Option<(u8, u8, u8)>,
    pub error: String,
}

pub fn dir() -> PathBuf { media::data_dir().join("modules") }

fn header(source: &str, key: &str) -> String {
    source.lines().take_while(|l| l.starts_with("--")).find_map(|l| l.trim_start_matches('-').trim().strip_prefix(key)?.trim().strip_prefix(':')).unwrap_or("").trim().chars().take(60).collect()
}

/// песочница: только таблицы, строки и математика, с пределом памяти и времени на разбор
fn sandbox() -> mlua::Result<Lua> {
    let lua = Lua::new_with(StdLib::TABLE | StdLib::STRING | StdLib::MATH, LuaOptions::default())?;
    lua.set_memory_limit(64 << 20)?;
    for name in ["dofile", "loadfile", "load", "require", "print", "collectgarbage"] { lua.globals().set(name, Value::Nil)?; }
    Ok(lua)
}

fn limit(lua: &Lua, seconds: u64) {
    let start = Instant::now();
    lua.set_hook(mlua::HookTriggers::new().every_nth_instruction(10_000), move |_, _| {
        if start.elapsed().as_secs() >= seconds { Err(mlua::Error::runtime("модуль работает слишком долго")) } else { Ok(mlua::VmState::Continue) }
    });
}

fn strings(t: &Table, key: &str) -> Vec<String> { t.get::<Option<Vec<String>>>(key).ok().flatten().unwrap_or_default() }
fn text(t: &Table, key: &str) -> String { t.get::<Option<String>>(key).ok().flatten().unwrap_or_default().chars().take(40).collect() }

fn control(c: Table) -> Control {
    let kind = text(&c, "type");
    let number = |k: &str, d: f32| c.get::<Option<f32>>(k).ok().flatten().filter(|v| v.is_finite()).unwrap_or(d);
    let options: Vec<String> = strings(&c, "options").into_iter().take(12).collect();
    let (min, max, value) = match kind.as_str() {
        "toggle" => (0.0, 1.0, f32::from(u8::from(c.get::<bool>("default").unwrap_or(false)))),
        "choice" => (1.0, options.len().max(1) as f32, number("default", 1.0)),
        _ => { let min = number("min", 0.0); let max = number("max", 100.0).max(min + 1.0); (min, max, number("default", min.max(0.0))) }
    };
    Control { id: text(&c, "id"), title: text(&c, "title"), value: value.clamp(min, max), min, max, options, hz: number("hz", 0.0).clamp(0.0, 22000.0), kind }
}

fn describe(lua: &Lua, source: &str, m: &mut Module) -> mlua::Result<()> {
    limit(lua, 2);
    let table: Table = lua.load(source).set_name("module").eval()?;
    if let Some(list) = table.get::<Option<Vec<Table>>>("buttons")? {
        for b in list.into_iter().take(8) {
            let icon = match text(&b, "icon").as_str() { "audio" => "vol_ed", "video" => "frames", "image" => "crop", _ => "more" };
            let window = b.get::<Option<Vec<Table>>>("window")?.unwrap_or_default().into_iter().take(24).map(control).collect();
            m.buttons.push(Button { id: text(&b, "id"), title: text(&b, "title"), icon, files: strings(&b, "files"), window, preview: text(&b, "preview") });
        }
    }
    m.hide = strings(&table, "hide");
    m.first = strings(&table, "first");
    if let Some(r) = table.get::<Option<Table>>("rename")? { m.rename = r.pairs::<String, String>().flatten().collect(); }
    if let Some(a) = table.get::<Option<Vec<u8>>>("accent")? { if let [r, g, b] = a[..] { m.accent = Some((r, g, b)); } }
    Ok(())
}

/// описание: все строки -- description: из шапки
fn description(source: &str) -> String {
    let lines: Vec<&str> = source.lines().take_while(|l| l.starts_with("--")).filter_map(|l| l.trim_start_matches('-').trim().strip_prefix("description:")).map(str::trim).collect();
    lines.join(" ").chars().take(400).collect()
}

/// похож ли файл на модуль: расширение .lua и строка -- api: в шапке
pub fn looks_like(file: &Path) -> bool {
    file.extension().is_some_and(|e| e.eq_ignore_ascii_case("lua")) && file.metadata().is_ok_and(|m| m.len() < 262_144)
        && std::fs::read_to_string(file).is_ok_and(|s| !header(&s, "api").is_empty())
}

/// фильтр звука для прослушивания: функция модуля button.preview от значений окна, с той же проверкой фильтров
pub fn preview_filter(module: &Path, b: &Button, values: &[f32]) -> Option<String> {
    let source = std::fs::read_to_string(module).ok()?;
    let lua = sandbox().ok()?;
    limit(&lua, 2);
    let table: Table = lua.load(&source).set_name("module").eval().ok()?;
    let f: Function = table.get(b.preview.as_str()).ok()?;
    let chain: String = f.call(values_table(&lua, b, values).ok()?).ok()?;
    (chain.is_empty() || filters_ok(&chain)).then_some(chain)
}

fn values_table(lua: &Lua, b: &Button, values: &[f32]) -> mlua::Result<Table> {
    let v = lua.create_table()?;
    for (c, &value) in b.window.iter().zip(values) {
        if c.kind == "toggle" { v.set(c.id.as_str(), value > 0.5)?; }
        else if value.fract() == 0.0 { v.set(c.id.as_str(), value as i64)?; }
        else { v.set(c.id.as_str(), value)?; }
    }
    Ok(v)
}

pub fn parse(file: &Path, source: &str) -> Module {
    let mut m = Module { file: file.into(), name: header(source, "name"), author: header(source, "author"), version: header(source, "version"), needs: header(source, "needs"), description: description(source),
        on: file.extension().is_some_and(|e| e == "lua"), ..Default::default() };
    if m.name.is_empty() { m.name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned(); }
    if header(source, "api") != "1" { m.error = "нужна строка -- api: 1".into(); return m; }
    if let Err(e) = sandbox().and_then(|lua| describe(&lua, source, &mut m)) { m.error = e.to_string().lines().next().unwrap_or("").to_string(); }
    m
}

/// все модули: включённые .lua и выключенные .lua.off
pub fn all() -> Vec<Module> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir()).map(|d| d.flatten().map(|e| e.path()).filter(|p| { let n = p.to_string_lossy(); n.ends_with(".lua") || n.ends_with(".lua.off") }).collect()).unwrap_or_default();
    files.sort();
    files.iter().map(|f| parse(f, &std::fs::read_to_string(f).unwrap_or_default())).collect()
}

/// кнопки, доступные кольцу: действие кнопки - "mod:номер"
static SHOWN: Mutex<Vec<(PathBuf, Button)>> = Mutex::new(Vec::new());
static ACTS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// Item хранит действие как &'static str, поэтому имена заводятся один раз и переиспользуются
fn act(i: usize) -> &'static str {
    let mut a = ACTS.lock().unwrap_or_else(|e| e.into_inner());
    while a.len() <= i { let n = a.len(); a.push(Box::leak(format!("mod:{n}").into_boxed_str())); }
    a[i]
}

pub fn button(a: &str) -> Option<(PathBuf, Button)> {
    let i: usize = a.strip_prefix("mod:")?.parse().ok()?;
    SHOWN.lock().unwrap_or_else(|e| e.into_inner()).get(i).cloned()
}

fn is(item: &Item, key: &str) -> bool { item.act == key || item.label == t(key) }

/// изменения от модулей в кольце файлов; kind как у media::kind
pub fn apply(ring: &mut Vec<Item>, kind: usize, modules: &[Module]) {
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    shown.clear();
    let group = ["photo", "video", "audio", "other", "pdf", "folder"].get(kind).copied().unwrap_or("other");
    for m in modules.iter().filter(|m| m.on && m.error.is_empty()) {
        ring.retain(|i| !m.hide.iter().any(|h| is(i, h)));
        for i in ring.iter_mut() {
            i.sub.retain(|c| !m.hide.iter().any(|h| is(c, h)));
            if let Some((_, to)) = m.rename.iter().find(|(from, _)| is(i, from)) { i.label = to.clone(); }
            for c in i.sub.iter_mut() { if let Some((_, to)) = m.rename.iter().find(|(from, _)| is(c, from)) { c.label = to.clone(); } }
        }
        for key in m.first.iter().rev() {
            if let Some(at) = ring.iter().position(|i| is(i, key)) { let i = ring.remove(at); ring.insert(0, i); }
        }
        for b in m.buttons.iter().filter(|b| b.files.iter().any(|f| f == group)) {
            ring.push(Item { label: b.title.clone(), act: act(shown.len()), sub: Vec::new() });
            shown.push((m.file.clone(), b.clone()));
        }
    }
}

pub fn accent(modules: &[Module]) -> Option<(u8, u8, u8)> { modules.iter().filter(|m| m.on && m.error.is_empty()).filter_map(|m| m.accent).next_back() }

const FILTERS: &[&str] = &["acompressor", "acrossover", "adelay", "aecho", "afade", "afftdn", "alimiter", "allpass", "amix", "aphaser", "apulsator", "aresample", "areverse", "asetrate", "atempo", "atrim", "bandpass", "bandreject", "bass", "biquad", "chorus", "compand", "crystalizer", "dynaudnorm", "equalizer", "extrastereo", "flanger", "highpass", "highshelf", "loudnorm", "lowpass", "lowshelf", "pan", "silenceremove", "speechnorm", "stereowiden", "treble", "tremolo", "vibrato", "volume",
    "colorbalance", "colorchannelmixer", "crop", "curves", "eq", "fade", "fps", "format", "gblur", "hflip", "hue", "negate", "noise", "pad", "reverse", "rotate", "scale", "setpts", "transpose", "trim", "unsharp", "vflip", "vignette"];

/// только известные фильтры: среди прочих есть читающие файлы и загружающие библиотеки
fn filters_ok(graph: &str) -> bool {
    !graph.contains(['\'', '\\']) && graph.split([',', ';']).all(|part| {
        let mut p = part.trim();
        while p.starts_with('[') { let Some(end) = p.find(']') else { return false }; p = p[end + 1..].trim_start(); }
        FILTERS.contains(&p.split(['=', '[']).next().unwrap_or("").trim())
    })
}

/// читать можно только выбранные файлы, писать - только в имена, выданные output
pub fn check_args(args: &[String], inputs: &[String], outputs: &[String]) -> Result<(), String> {
    let mut it = args.iter();
    let plain = |v: &str| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || "._:+-?[]".contains(c)) && !v.contains("://");
    let mut wrote = false;
    while let Some(a) = it.next() {
        let ok = match a.as_str() {
            "-i" => it.next().is_some_and(|v| inputs.contains(v)),
            "-af" | "-vf" | "-filter_complex" => it.next().is_some_and(|v| filters_ok(v)),
            "-c" | "-c:a" | "-c:v" | "-b:a" | "-b:v" | "-map" | "-ss" | "-t" | "-crf" | "-preset" | "-ar" | "-ac" | "-q:a" | "-r" | "-pix_fmt" | "-frames:v" => it.next().is_some_and(|v| plain(v)),
            "-vn" | "-an" | "-sn" => true,
            o if outputs.iter().any(|x| x == o) => { wrote = true; true }
            _ => false,
        };
        if !ok { return Err(format!("{}: {a}", t("Модулю это запрещено"))); }
    }
    if wrote { Ok(()) } else { Err(t("Модулю это запрещено").into()) }
}

/// выполнить кнопку модуля; values - значения окна по порядку элементов; возвращает (результаты, сообщения)
pub fn run(module: &Path, b: &Button, files: &[PathBuf], values: &[f32]) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    let source = std::fs::read_to_string(module).map_err(|e| e.to_string())?;
    let inputs: Vec<String> = files.iter().map(|f| f.to_string_lossy().into_owned()).collect();
    let outputs = Rc::new(RefCell::new(Vec::<String>::new()));
    let notes = Rc::new(RefCell::new(Vec::<String>::new()));
    let go = || -> mlua::Result<()> {
        let lua = sandbox()?;
        let g = lua.globals();
        let (known, made) = (inputs.clone(), outputs.clone());
        g.set("output", lua.create_function(move |_, (file, suffix, ext): (String, String, Option<String>)| {
            if !known.contains(&file) { return Err(mlua::Error::runtime("output: файл не из выбранных")); }
            let suffix: String = suffix.chars().filter(|c| c.is_alphanumeric() || " _-".contains(*c)).take(30).collect();
            let src = PathBuf::from(&file);
            let ext: String = ext.unwrap_or_else(|| src.extension().unwrap_or_default().to_string_lossy().into_owned()).chars().filter(char::is_ascii_alphanumeric).take(5).collect();
            let out = photo::free_path(&src, if suffix.is_empty() { "_mod" } else { &suffix }, &ext).to_string_lossy().into_owned();
            made.borrow_mut().push(out.clone());
            Ok(out)
        })?)?;
        let (known, made) = (inputs.clone(), outputs.clone());
        g.set("ffmpeg", lua.create_function(move |_, args: Vec<String>| {
            check_args(&args, &known, &made.borrow()).map_err(mlua::Error::runtime)?;
            media::run_module_ffmpeg(&args).map_err(mlua::Error::runtime)
        })?)?;
        let said = notes.clone();
        g.set("notify", lua.create_function(move |_, text: Variadic<String>| {
            if said.borrow().len() < 3 { said.borrow_mut().push(text.join(" ").chars().take(80).collect()); }
            Ok(MultiValue::new())
        })?)?;
        limit(&lua, 3600);
        let table: Table = lua.load(&source).set_name("module").eval()?;
        let f: Function = table.get(b.id.as_str())?;
        let v = values_table(&lua, b, values)?;
        f.call::<()>((lua.create_sequence_from(inputs.clone())?, v))
    };
    go().map_err(|e| e.to_string().lines().next().unwrap_or("").to_string())?;
    let made = outputs.borrow().iter().map(PathBuf::from).filter(|p| p.exists()).collect();
    let said = notes.borrow().clone();
    Ok((made, said))
}

#[cfg(test)]
mod tests {
    use super::*;
    const EQ: &str = include_str!("../examples/modules/equalizer.lua");

    #[test]
    fn examples_load_and_change_the_ring() {
        let eq = parse(Path::new("equalizer.lua"), EQ);
        assert_eq!((eq.error.as_str(), eq.buttons.len(), eq.buttons[0].window.len(), eq.on), ("", 1, 11, true));
        assert_eq!(parse(Path::new("t.lua.off"), TEMPLATE).error, "");
        let changed = parse(Path::new("x.lua"), "-- api: 1\nreturn { hide = {\"Фильтр\", \"gif\"}, rename = { [\"Сжать\"] = \"Ужать\" }, first = {\"Кадр\"} }");
        let mut ring = crate::items::ring(0, &[], "png", false, 1);
        apply(&mut ring, 0, &[changed, eq.clone()]);
        assert_eq!(ring[0].label, t("Кадр"));
        assert!(ring.iter().any(|i| i.label == "Ужать") && !ring.iter().any(|i| i.label == t("Фильтр")) && !ring.iter().any(|i| i.label == "Эквалайзер"));
        let mut audio = crate::items::ring(2, &[], "mp3", false, 1);
        apply(&mut audio, 2, &[eq]);
        assert_eq!(audio.last().map(|i| (i.label.as_str(), button(i.act).is_some())), Some(("Эквалайзер", true)));
    }

    #[test]
    fn sandbox_has_no_way_out() {
        for code in ["os.execute('x')", "io.open('x')", "require('x')", "load('return 1')()", "dofile('x')", "while true do end"] {
            assert!(!parse(Path::new("bad.lua"), &format!("-- api: 1\n{code}\nreturn {{}}")).error.is_empty(), "{code}");
        }
        let (i, o) = (vec!["in.mp3".to_string()], vec!["out.mp3".to_string()]);
        let check = |a: &[&str]| check_args(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>(), &i, &o).is_ok();
        assert!(check(&["-i", "in.mp3", "-af", "equalizer=f=60:t=o:w=1:g=3,alimiter=limit=0.95", "out.mp3"]));
        assert!(!check(&["-i", "secret.txt", "out.mp3"]));
        assert!(!check(&["-i", "in.mp3", "C:\\evil.bat"]));
        assert!(!check(&["-i", "in.mp3", "-af", "amovie=secret.wav", "out.mp3"]));
        assert!(!check(&["-i", "in.mp3", "-f", "tee", "out.mp3"]));
        assert!(!check(&["-i", "in.mp3", "-vf", "scale=10,movie=x", "out.mp3"]));
    }

    #[test]
    fn equalizer_really_processes_sound() {
        let Some(tool) = media::ffmpeg() else { return };
        let dir = std::env::temp_dir().join(format!("altring_eq_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("song.wav");
        assert!(std::process::Command::new(tool).args(["-loglevel", "error", "-f", "lavfi", "-i", "sine=f=1000:d=1"]).arg(&song).status().unwrap().success());
        let script = dir.join("eq.lua");
        std::fs::write(&script, EQ).unwrap();
        let m = parse(&script, EQ);
        let mut values: Vec<f32> = m.buttons[0].window.iter().map(|c| c.value).collect();
        values[4] = -12.0;
        let (made, said) = run(&script, &m.buttons[0], std::slice::from_ref(&song), &values).unwrap();
        assert_eq!((made.len(), said.len()), (1, 1));
        assert!(made[0].ends_with("song_eq.wav"));
        let level = |p: &Path| { let b = std::fs::read(p).unwrap(); b[100..].chunks_exact(2).map(|c| (i16::from_le_bytes([c[0], c[1]]) as f64).abs()).sum::<f64>() };
        assert!(level(&made[0]) < level(&song) * 0.5, "полоса 1 кГц убавлена");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn description_preview_and_detection() {
        let m = parse(Path::new("equalizer.lua"), EQ);
        assert!(m.description.len() > 20 && m.version == "1.1");
        let script = std::env::temp_dir().join(format!("altring_pv_{}.lua", std::process::id()));
        std::fs::write(&script, EQ).unwrap();
        assert!(looks_like(&script));
        let mut values: Vec<f32> = m.buttons[0].window.iter().map(|c| c.value).collect();
        values[0] = 6.0;
        assert_eq!(preview_filter(&script, &m.buttons[0], &values).as_deref(), Some("equalizer=f=60:t=o:w=1:g=6.0,alimiter=limit=0.95"));
        std::fs::write(&script, "print(1)").unwrap();
        assert!(!looks_like(&script));
        let _ = std::fs::remove_file(script);
    }
}
