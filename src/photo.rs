use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, ImageDecoder, ImageReader};
use std::{fs, path::{Path, PathBuf}};


/// 0 - верхний сектор, далее по часовой стрелке; None - мимо кольца
/// центр кружка i из count вокруг родителя с направлением mid; t - ход анимации
pub fn bubble(mid: f64, i: usize, count: usize, t: f64) -> (f64, f64) {
    let step = (180.0 / count as f64).min(30.0);
    let a = (mid + (i as f64 - (count as f64 - 1.0) / 2.0) * step).to_radians();
    let r = 130.0 + 75.0 * t;
    (r * a.cos(), r * a.sin())
}

pub fn outer(dx: i32, dy: i32, mid: f64, count: usize) -> Option<usize> {
    (0..count).find(|&i| { let (x, y) = bubble(mid, i, count, 1.0); (dx as f64 - x).hypot(dy as f64 - y) <= 37.0 })
}

pub fn sector(dx: i32, dy: i32, count: usize) -> Option<usize> {
    let r = (dx as f64).hypot(dy as f64);
    if !(63.0..160.0).contains(&r) { return None; }
    let a = (dy as f64).atan2(dx as f64).to_degrees();
    let step = 360.0 / count as f64;
    Some(((a + 450.0 + step / 2.0) % 360.0 / step) as usize)
}

pub fn free_path(src: &Path, suffix: &str, ext: &str) -> PathBuf {
    let stem = src.file_stem().unwrap_or_default().to_string_lossy();
    let mut p = src.with_file_name(format!("{stem}{suffix}.{ext}"));
    let mut i = 2;
    while p.exists() { p = src.with_file_name(format!("{stem}{suffix} ({i}).{ext}")); i += 1; }
    LAST_OUT.with(|l| *l.borrow_mut() = Some(p.clone()));
    p
}

thread_local! { static LAST_OUT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) }; }
/// последнее имя результата, выданное в этом потоке (для замены исходного файла); повторный вызов вернёт None
pub fn take_out() -> Option<PathBuf> { LAST_OUT.with(|l| l.borrow_mut().take()) }

pub fn convert(src: &Path, action: usize) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let mut decoder = ImageReader::open(src)?.with_guessed_format()?.into_decoder()?;
    let turn = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(turn);
    let scale = [1.0, 1.0, 1.0, 0.75, 0.5, 0.25][action];
    if scale < 1.0 {
        let side = |v: u32| ((v as f64 * scale) as u32).max(1);
        img = img.resize_exact(side(img.width()), side(img.height()), FilterType::Lanczos3);
    }
    let old = src.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let jpg = matches!(action, 0 | 2) || (action > 2 && (old == "jpg" || old == "jpeg"));
    let out = free_path(src, ["", "", "_small", "_75", "_50", "_25"][action], if jpg { "jpg" } else { "png" });
    if jpg {
        // прозрачные пиксели ложатся на белый фон
        let rgba = img.to_rgba8();
        let flat = image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
            let [r, g, b, a] = rgba.get_pixel(x, y).0;
            let mix = |c: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32)) / 255) as u8;
            image::Rgb([mix(r), mix(g), mix(b)])
        });
        let mut data = Vec::new();
        flat.write_with_encoder(JpegEncoder::new_with_quality(&mut data, if action == 2 { 65 } else { 92 }))?;
        if action == 2 && data.len() as u64 >= fs::metadata(src)?.len() { return Err("уже сжато".into()); }
        fs::write(&out, data)?;
    } else {
        img.save(&out)?;
    }
    Ok(out)
}

/// вес результата: то же кодирование, но только в память
pub fn estimate(src: &Path, scale: f64) -> Option<u64> {
    let mut img = image::open(src).ok()?;
    let side = |v: u32| ((v as f64 * scale) as u32).max(1);
    if scale < 1.0 { img = img.resize_exact(side(img.width()), side(img.height()), FilterType::Triangle); }
    let jpg = scale == 1.0 || src.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
    let mut data = std::io::Cursor::new(Vec::new());
    if jpg { img.to_rgb8().write_with_encoder(JpegEncoder::new_with_quality(&mut data, if scale == 1.0 { 65 } else { 92 })).ok()?; }
    else { img.write_to(&mut data, image::ImageFormat::Png).ok()?; }
    Some(data.into_inner().len() as u64)
}

/// все картинки в один PDF, по странице на каждую
pub fn pdf(files: &[PathBuf], out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut doc = b"%PDF-1.4\n".to_vec();
    let mut at = Vec::new();
    let mut add = |doc: &mut Vec<u8>, head: String, stream: Option<&[u8]>| {
        at.push(doc.len());
        doc.extend(format!("{} 0 obj\n{head}\n", at.len()).bytes());
        if let Some(data) = stream { doc.extend(b"stream\n"); doc.extend(data); doc.extend(b"\nendstream\n"); }
        doc.extend(b"endobj\n");
    };
    add(&mut doc, "<</Type/Catalog/Pages 2 0 R>>".into(), None);
    let kids: Vec<String> = (0..files.len()).map(|i| format!("{} 0 R", 3 + 3 * i)).collect();
    add(&mut doc, format!("<</Type/Pages/Count {}/Kids[{}]>>", files.len(), kids.join(" ")), None);
    for (i, f) in files.iter().enumerate() {
        let img = image::open(f)?.to_rgb8();
        let mut jpg = Vec::new();
        img.write_with_encoder(JpegEncoder::new_with_quality(&mut jpg, 90))?;
        let (n, w, h) = (3 + 3 * i, img.width() * 3 / 4, img.height() * 3 / 4);
        add(&mut doc, format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 {w} {h}]/Resources<</XObject<</I {} 0 R>>>>/Contents {} 0 R>>", n + 2, n + 1), None);
        let draw = format!("q {w} 0 0 {h} 0 0 cm /I Do Q");
        add(&mut doc, format!("<</Length {}>>", draw.len()), Some(draw.as_bytes()));
        add(&mut doc, format!("<</Type/XObject/Subtype/Image/Width {}/Height {}/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode/Length {}>>", img.width(), img.height(), jpg.len()), Some(&jpg));
    }
    let xref = doc.len();
    doc.extend(format!("xref\n0 {}\n0000000000 65535 f \n", at.len() + 1).bytes());
    for o in &at { doc.extend(format!("{o:010} 00000 n \n").bytes()); }
    doc.extend(format!("trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF", at.len() + 1).bytes());
    fs::write(out, doc)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sectors() {
        assert_eq!(sector(0, -100, 6), Some(0));
        assert_eq!(sector(0, 100, 6), Some(3));
        assert_eq!(sector(-87, -50, 6), Some(5));
        assert_eq!(sector(0, 0, 6), None);
        assert_eq!((outer(0, -205, -90.0, 3), outer(0, 205, -90.0, 3)), (Some(1), None));
    }
    #[test]
    fn converts_without_overwriting() {
        let dir = std::env::temp_dir().join("altring_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("a.png");
        image::RgbaImage::new(40, 20).save(&src).unwrap();
        let first = convert(&src, 0).unwrap();
        let second = convert(&src, 0).unwrap();
        assert_ne!(first, second);
        assert_eq!(image::image_dimensions(convert(&src, 4).unwrap()).unwrap(), (20, 10));
    }
}

/// открыть фото с учётом поворота из EXIF (как на экране телефона)
pub fn open_oriented(f: &Path) -> Result<image::DynamicImage, Box<dyn std::error::Error>> {
    let mut decoder = image::ImageReader::open(f)?.with_guessed_format()?.into_decoder()?;
    let turn = image::ImageDecoder::orientation(&mut decoder)?;
    let mut img = image::DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(turn);
    Ok(img)
}
