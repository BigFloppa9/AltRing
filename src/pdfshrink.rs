//! сжатие PDF: картинки уменьшаются до ~150 dpi страницы A4 и пережимаются в JPEG
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, GrayImage, RgbImage};
use lopdf::{Document, Object, Stream};
use std::{error::Error, io::Read, path::Path};

const MAX_SIDE: u32 = 1800;
const QUALITY: u8 = 72;
const MIN_PIXELS: u32 = 60_000;

fn int(st: &Stream, key: &[u8]) -> Option<u32> { st.dict.get(key).ok().and_then(|o| o.as_i64().ok()).and_then(|v| u32::try_from(v).ok()) }

/// PNG-предикторы (10-15): строка начинается с байта фильтра
fn unpredict(data: &[u8], colors: usize, columns: usize) -> Option<Vec<u8>> {
    let row = colors * columns;
    if data.len() % (row + 1) != 0 { return None; }
    let mut out: Vec<u8> = Vec::with_capacity(data.len());
    for (y, chunk) in data.chunks(row + 1).enumerate() {
        let (kind, line) = (chunk[0], &chunk[1..]);
        for (x, &b) in line.iter().enumerate() {
            let a = if x >= colors { out[y * row + x - colors] as i32 } else { 0 };
            let up = if y > 0 { out[(y - 1) * row + x] as i32 } else { 0 };
            let c = if x >= colors && y > 0 { out[(y - 1) * row + x - colors] as i32 } else { 0 };
            let add = match kind {
                0 => 0,
                1 => a,
                2 => up,
                3 => (a + up) / 2,
                4 => { let p = a + up - c; let (pa, pb, pc) = ((p - a).abs(), (p - up).abs(), (p - c).abs()); if pa <= pb && pa <= pc { a } else if pb <= pc { up } else { c } }
                _ => return None,
            };
            out.push((b as i32 + add) as u8);
        }
    }
    Some(out)
}

/// новая картинка JPEG для потока, если она получается меньше: (байты, ширина, высота, компонентов)
fn recompress(st: &Stream) -> Option<(Vec<u8>, u32, u32, usize)> {
    if st.dict.get(b"ImageMask").ok().and_then(|o| o.as_bool().ok()) == Some(true) { return None; }
    let (w, h) = (int(st, b"Width")?, int(st, b"Height")?);
    if w * h < MIN_PIXELS { return None; }
    let filters = st.filters().ok()?;
    let [filter] = filters.as_slice() else { return None };
    let space = st.dict.get(b"ColorSpace").ok();
    if space.and_then(|o| o.as_name_str().ok()) == Some("DeviceCMYK") { return None; }
    let img: DynamicImage = match filter.as_str() {
        "DCTDecode" => image::load_from_memory_with_format(&st.content, image::ImageFormat::Jpeg).ok()?,
        "FlateDecode" => {
            if int(st, b"BitsPerComponent").unwrap_or(8) != 8 { return None; }
            let mut raw = Vec::new();
            flate2::read::ZlibDecoder::new(st.content.as_slice()).read_to_end(&mut raw).ok()?;
            let params = st.dict.get(b"DecodeParms").ok().and_then(|o| o.as_dict().ok());
            let predictor = params.and_then(|p| p.get(b"Predictor").ok()).and_then(|o| o.as_i64().ok()).unwrap_or(1);
            let comps = match space.and_then(|o| o.as_name_str().ok()) {
                Some("DeviceGray") => 1,
                Some("DeviceRGB") => 3,
                _ => { let n = (w * h) as usize; if raw.len() >= n * 3 && predictor < 10 { 3 } else if raw.len() >= n && raw.len() < n * 2 + h as usize * 2 { 1 } else { return None } }
            };
            if predictor >= 10 { raw = unpredict(&raw, comps, w as usize)?; } else if predictor != 1 { return None; }
            if raw.len() != (w * h) as usize * comps { return None; }
            if comps == 3 { DynamicImage::ImageRgb8(RgbImage::from_raw(w, h, raw)?) } else { DynamicImage::ImageLuma8(GrayImage::from_raw(w, h, raw)?) }
        }
        _ => return None,
    };
    let gray = !img.color().has_color();
    let img = if img.width().max(img.height()) > MAX_SIDE {
        let k = MAX_SIDE as f32 / img.width().max(img.height()) as f32;
        img.resize(((img.width() as f32 * k) as u32).max(1), ((img.height() as f32 * k) as u32).max(1), FilterType::Triangle)
    } else { img };
    let mut bytes = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut bytes, QUALITY);
    if gray { img.to_luma8().write_with_encoder(encoder).ok()?; } else { img.to_rgb8().write_with_encoder(encoder).ok()?; }
    (bytes.len() < st.content.len()).then_some((bytes, img.width(), img.height(), if gray { 1 } else { 3 }))
}

pub fn shrink(src: &Path, out: &Path) -> Result<(), Box<dyn Error>> {
    let mut doc = Document::load(src)?;
    let ids: Vec<_> = doc.objects.keys().cloned().collect();
    for id in ids {
        let Some(Object::Stream(st)) = doc.objects.get_mut(&id) else { continue };
        if st.dict.get(b"Subtype").ok().and_then(|o| o.as_name_str().ok()) != Some("Image") { continue }
        let Some((bytes, w, h, comps)) = recompress(st) else { continue };
        let from_flate = st.filters().is_ok_and(|f| f.first().is_some_and(|n| n == "FlateDecode"));
        st.dict.set("Filter", "DCTDecode");
        st.dict.remove(b"DecodeParms");
        st.dict.set("Width", w as i64);
        st.dict.set("Height", h as i64);
        st.dict.set("BitsPerComponent", 8);
        if from_flate && st.dict.get(b"ColorSpace").ok().is_some_and(|o| o.as_name_str().is_ok()) { st.dict.set("ColorSpace", if comps == 1 { "DeviceGray" } else { "DeviceRGB" }); }
        st.set_content(bytes);
    }
    doc.prune_objects();
    doc.compress();
    doc.save(out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn big_photo_pdf_gets_smaller() {
        let dir = std::env::temp_dir().join("altring_pdf");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut img = image::RgbImage::new(3000, 2000);
        let mut seed = 7u32;
        for (x, y, p) in img.enumerate_pixels_mut() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *p = image::Rgb([((x / 7 + (seed >> 28)) % 256) as u8, ((y / 5) % 256) as u8, (seed >> 24) as u8]);
        }
        let jpg = dir.join("a.jpg");
        img.save(&jpg).unwrap();
        let (src, out) = (dir.join("a.pdf"), dir.join("b.pdf"));
        crate::photo::pdf(&[jpg], &src).unwrap();
        super::shrink(&src, &out).unwrap();
        let (a, b) = (std::fs::metadata(&src).unwrap().len(), std::fs::metadata(&out).unwrap().len());
        assert!(b < a, "{b} должно быть меньше {a}");
        let doc = lopdf::Document::load(&out).unwrap();
        assert_eq!(doc.get_pages().len(), 1);
    }

    #[test]
    fn flate_image_with_png_predictor() {
        use lopdf::{dictionary, Document, Object, Stream};
        use std::io::Write;
        let (w, h) = (500usize, 400usize);
        // фильтр Sub (1) на каждой строке: значения нарастают, картинка гладкая
        let mut raw = Vec::new();
        for y in 0..h { raw.push(1u8); for x in 0..w * 3 { raw.push(if x < 3 { (y % 200) as u8 } else { (x % 3 * 2) as u8 }); } }
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::none());
        z.write_all(&raw).unwrap();
        let data = z.finish().unwrap();
        let mut doc = Document::with_version("1.5");
        let img = doc.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w as i64, "Height" => h as i64, "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8, "Filter" => "FlateDecode", "DecodeParms" => dictionary! { "Predictor" => 15, "Colors" => 3, "Columns" => w as i64 } }, data));
        let pages = doc.new_object_id();
        let content = doc.add_object(Stream::new(dictionary! {}, b"q 100 0 0 80 10 10 cm /Im0 Do Q".to_vec()));
        let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()], "Contents" => content,
            "Resources" => dictionary! { "XObject" => dictionary! { "Im0" => img } } });
        doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }));
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", catalog);
        let dir = std::env::temp_dir().join("altring_pdf2");
        std::fs::create_dir_all(&dir).unwrap();
        let (src, out) = (dir.join("a.pdf"), dir.join("b.pdf"));
        doc.save(&src).unwrap();
        super::shrink(&src, &out).unwrap();
        let loaded = Document::load(&out).unwrap();
        let converted = loaded.objects.values().any(|o| matches!(o, Object::Stream(st) if st.filters().is_ok_and(|f| f == ["DCTDecode"])));
        assert!(converted, "картинка должна стать JPEG");
    }
}
