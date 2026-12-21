//! удаление фона: нейросеть silueta (ONNX, 44 МБ) работает на процессоре через tract, видеокарта и внешние библиотеки не нужны.
//! Модель скачивается один раз при первом использовании и лежит в папке данных.
use image::{imageops::FilterType, GrayImage, RgbaImage};
use std::{collections::HashMap, error::Error, path::{Path, PathBuf}};
use tract_onnx::prelude::*;

const URL: &str = "https://github.com/danielgatis/rembg/releases/download/v0.0.0/silueta.onnx";
const SIZE: u64 = 44_173_029;
const SIDE: usize = 320;

pub fn model_path() -> PathBuf { crate::media::data_dir().join("silueta.onnx") }

fn complete(p: &Path) -> bool { p.metadata().is_ok_and(|m| m.len() == SIZE) }

/// модель на диске; при первом запуске скачивается через curl.exe (есть в Windows 10 и 11)
pub fn ensure_model() -> Result<PathBuf, Box<dyn Error>> {
    let path = model_path();
    if complete(&path) { return Ok(path); }
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    let part = path.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let ok = crate::media::quiet(if cfg!(windows) { "curl.exe" } else { "curl" }).args(["-L", "--fail", "-sS", "--retry", "2", "-o"]).arg(&part).arg(URL).status().is_ok_and(|s| s.success());
    if !ok || !complete(&part) { let _ = std::fs::remove_file(&part); return Err("модель не скачалась".into()); }
    std::fs::rename(&part, &path)?;
    Ok(path)
}

/// вход сети: 320×320, цвета делятся на максимум и нормируются (как в rembg)
pub fn input(img: &RgbaImage) -> Vec<f32> {
    let small = image::imageops::resize(img, SIDE as u32, SIDE as u32, FilterType::Lanczos3);
    let top = small.pixels().flat_map(|p| p.0[..3].iter().copied()).max().unwrap_or(255).max(1) as f32;
    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const STD: [f32; 3] = [0.229, 0.224, 0.225];
    let mut v = vec![0f32; 3 * SIDE * SIDE];
    for (i, p) in small.pixels().enumerate() { for c in 0..3 { v[c * SIDE * SIDE + i] = (p.0[c] as f32 / top - MEAN[c]) / STD[c]; } }
    v
}

/// маска нужного размера (255 - предмет) из выхода сети
pub fn mask(out: &[f32], w: u32, h: u32) -> GrayImage {
    let (lo, hi) = out.iter().fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
    let span = (hi - lo).max(1e-6);
    let small = GrayImage::from_fn(SIDE as u32, SIDE as u32, |x, y| image::Luma([(((out[y as usize * SIDE + x as usize] - lo) / span) * 255.0).round() as u8]));
    image::imageops::resize(&small, w, h, FilterType::Lanczos3)
}

pub fn infer(img: &RgbaImage, model: &Path) -> Result<GrayImage, Box<dyn Error>> {
    let net = tract_onnx::onnx().model_for_path(model)?
        .with_input_fact(0, f32::fact([1, 3, SIDE, SIDE]).into())?
        .into_optimized()?.into_runnable()?;
    let tensor = Tensor::from_shape(&[1, 3, SIDE, SIDE], &input(img))?;
    let out = net.run(tvec!(tensor.into()))?;
    let view = out[0].to_plain_array_view::<f32>()?;
    let flat: Vec<f32> = view.iter().copied().collect();
    if flat.len() != SIDE * SIDE { return Err("неожиданный ответ сети".into()); }
    Ok(mask(&flat, img.width(), img.height()))
}

/// прозрачность по маске; края слегка подтягиваются, чтобы не оставалось светлой каймы
pub fn cut(img: &RgbaImage, mask: &GrayImage) -> RgbaImage {
    let mut out = img.clone();
    for (p, m) in out.pixels_mut().zip(mask.pixels()) {
        let a = ((m.0[0] as f32 / 255.0 - 0.12) / 0.76).clamp(0.0, 1.0);
        let a = a * a * (3.0 - 2.0 * a);
        p.0[3] = (p.0[3] as f32 * a).round() as u8;
    }
    out
}

/// рисунок на однотонном фоне (мультяшная картинка, логотип): сеть для таких картинок ошибается и «съедает» части предмета,
/// поэтому фон убирается заливкой от краёв, а сеть не нужна. Для фотографий возвращает None.
pub fn flat_cut(img: &RgbaImage) -> Option<RgbaImage> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w < 8 || h < 8 { return None; }
    // рисунок: мало разных цветов (у фотографии их тысячи)
    let mut seen = std::collections::HashSet::new();
    for p in img.pixels() { seen.insert((p.0[0] >> 4, p.0[1] >> 4, p.0[2] >> 4)); if seen.len() > 600 { return None; } }
    // цвет фона: самый частый на рамке, не меньше 60% рамки
    let edge = |i: usize| -> (usize, usize) { let n = 2 * (w + h); let k = i % n; if k < w { (k, 0) } else if k < w + h { (w - 1, k - w) } else if k < 2 * w + h { (2 * w + h - 1 - k, h - 1) } else { (0, n - 1 - k) } };
    let mut votes: HashMap<[u8; 3], usize> = HashMap::new();
    let n = 2 * (w + h);
    for i in 0..n { let (x, y) = edge(i); let p = img.get_pixel(x as u32, y as u32).0; *votes.entry([p[0] >> 2 << 2, p[1] >> 2 << 2, p[2] >> 2 << 2]).or_default() += 1; }
    let (&key, &cnt) = votes.iter().max_by_key(|(_, c)| **c)?;
    if cnt * 10 < n * 6 { return None; }
    let bg = [key[0] as i32 + 1, key[1] as i32 + 1, key[2] as i32 + 1];
    let dist = |p: &image::Rgba<u8>| (0..3).map(|c| (p.0[c] as i32 - bg[c]).abs()).max().unwrap_or(0);
    const TOL: i32 = 20;
    // заливка от краёв по цвету фона
    let mut gone = vec![false; w * h];
    let mut stack: Vec<usize> = Vec::new();
    for i in 0..n { let (x, y) = edge(i); let k = y * w + x; if !gone[k] && dist(img.get_pixel(x as u32, y as u32)) <= TOL { gone[k] = true; stack.push(k); } }
    while let Some(k) = stack.pop() {
        let (x, y) = (k % w, k / w);
        for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
            if nx >= w || ny >= h { continue; }
            let j = ny * w + nx;
            if !gone[j] && dist(img.get_pixel(nx as u32, ny as u32)) <= TOL { gone[j] = true; stack.push(j); }
        }
    }
    let share = gone.iter().filter(|g| **g).count() as f32 / (w * h) as f32;
    if !(0.03..0.97).contains(&share) { return None; }
    let mut out = img.clone();
    for y in 0..h {
        for x in 0..w {
            let k = y * w + x;
            let p = out.get_pixel_mut(x as u32, y as u32);
            if gone[k] { p.0[3] = 0; continue; }
            // граничный пиксель со сглаживанием: часть цвета принадлежит фону, возвращаем предмету его цвет
            let near = [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)].iter().any(|&(nx, ny)| nx < w && ny < h && gone[ny * w + nx]);
            if near {
                let d = dist(p) as f32;
                let a = (d / 110.0).clamp(0.0, 1.0).max(0.25);
                if a < 1.0 { for c in 0..3 { p.0[c] = ((p.0[c] as f32 - bg[c] as f32 * (1.0 - a)) / a).round().clamp(0.0, 255.0) as u8; } }
                p.0[3] = (p.0[3] as f32 * a).round() as u8;
            }
        }
    }
    Some(out)
}

/// фото без фона рядом с исходным: _nobg.png
pub fn remove(f: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let img = crate::photo::open_oriented(f)?.to_rgba8();
    let out = crate::photo::free_path(f, "_nobg", "png");
    if let Some(done) = flat_cut(&img) { done.save(&out)?; return Ok(out); }
    let model = ensure_model()?;
    cut(&img, &infer(&img, &model)?).save(&out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_is_normalized_and_planar() {
        let img = RgbaImage::from_pixel(64, 48, image::Rgba([255, 0, 0, 255]));
        let v = input(&img);
        assert_eq!(v.len(), 3 * SIDE * SIDE);
        // красный канал в конце деления на максимум = 1: (1 - 0.485) / 0.229
        assert!((v[0] - (1.0 - 0.485) / 0.229).abs() < 1e-3);
        // зелёный = 0: (0 - 0.456) / 0.224
        assert!((v[SIDE * SIDE] - (-0.456 / 0.224)).abs() < 1e-3);
    }

    #[test]
    fn mask_stretches_to_full_range_and_size() {
        let mut out = vec![0.2f32; SIDE * SIDE];
        for i in 0..SIDE * SIDE / 2 { out[i] = 0.6; }
        let m = mask(&out, 100, 50);
        assert_eq!((m.width(), m.height()), (100, 50));
        assert_eq!(m.get_pixel(50, 2).0[0], 255);
        assert_eq!(m.get_pixel(50, 47).0[0], 0);
    }

    #[test]
    fn cut_makes_background_transparent() {
        let img = RgbaImage::from_pixel(2, 1, image::Rgba([10, 20, 30, 255]));
        let m = GrayImage::from_vec(2, 1, vec![0, 255]).unwrap();
        let out = cut(&img, &m);
        assert_eq!(out.get_pixel(0, 0).0, [10, 20, 30, 0]);
        assert_eq!(out.get_pixel(1, 0).0[3], 255);
    }

    /// рисунок на белом фоне: тело не пропадает, фон прозрачный, сеть не нужна
    #[test]
    fn flat_drawing_is_cut_by_fill() {
        let photo = Path::new("/home/claude/model/toothless.png");
        if !photo.exists() { return; }
        let img = image::open(photo).unwrap().to_rgba8();
        let out = flat_cut(&img).expect("рисунок на белом фоне");
        assert_eq!(out.get_pixel(3, 3).0[3], 0);
        // нижняя часть тела (чёрная) остаётся непрозрачной
        let (w, h) = out.dimensions();
        assert_eq!(out.get_pixel(w / 2 + 40, h - 20).0[3], 255);
        out.save("/tmp/nobg_flat.png").unwrap();
        let mut bg = RgbaImage::from_pixel(w, h, image::Rgba([60, 200, 90, 255]));
        image::imageops::overlay(&mut bg, &out, 0, 0);
        bg.save("/tmp/nobg_flat_on_green.png").unwrap();
    }

    /// фотография (много цветов) идёт через сеть
    #[test]
    fn photo_is_not_flat() {
        let img = RgbaImage::from_fn(200, 200, |x, y| image::Rgba([(x * 3 % 256) as u8, (y * 5 % 256) as u8, ((x * y) % 256) as u8, 255]));
        assert!(flat_cut(&img).is_none());
    }

    /// настоящая сеть на настоящем снимке; нужна скачанная модель и файл (иначе тест пропускается)
    #[test]
    fn real_model_cuts_the_subject() {
        let (model, photo) = (Path::new("/home/claude/model/silueta.onnx"), Path::new("/home/claude/model/flower.jpg"));
        if !model.exists() || !photo.exists() { return; }
        let img = image::open(photo).unwrap().to_rgba8();
        let t = std::time::Instant::now();
        let m = infer(&img, model).unwrap();
        eprintln!("инференс {:?}", t.elapsed());
        let out = cut(&img, &m);
        out.save("/tmp/nobg_flower.png").unwrap();
        let mut bg = RgbaImage::from_pixel(img.width(), img.height(), image::Rgba([40, 200, 90, 255]));
        image::imageops::overlay(&mut bg, &out, 0, 0);
        bg.save("/tmp/nobg_flower_on_green.png").unwrap();
        let kept = m.pixels().filter(|p| p.0[0] > 128).count() as f32 / (m.width() * m.height()) as f32;
        eprintln!("предмет занимает {:.0}%", kept * 100.0);
        assert!(kept > 0.03 && kept < 0.95);
    }
}
