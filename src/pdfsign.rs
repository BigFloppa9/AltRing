//! подпись PDF: штрихи пера ложатся на страницу векторной линией (без картинок), текст страницы не трогается
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::{error::Error, path::Path};

/// толщина пера в долях ширины видимой страницы (так же рисует редактор)
pub const PEN: f32 = 0.0028;

/// штрих: страница с нуля, цвет, точки в долях видимой страницы (как её показывает просмотр)
pub struct Stroke { pub page: u32, pub color: [u8; 3], pub pts: Vec<(f32, f32)> }

pub fn page_count(f: &Path) -> usize { Document::load(f).map_or(0, |d| d.get_pages().len()) }

/// атрибут страницы с наследованием по цепочке Parent
fn inherited(doc: &Document, mut id: ObjectId, key: &[u8]) -> Option<Object> {
    for _ in 0..32 {
        let d = doc.get_dictionary(id).ok()?;
        if let Ok(o) = d.get(key) { return doc.dereference(o).ok().map(|(_, o)| o.clone()); }
        id = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn rect(doc: &Document, page: ObjectId, key: &[u8]) -> Option<[f32; 4]> {
    let Object::Array(a) = inherited(doc, page, key)? else { return None };
    let v: Vec<f32> = a.iter().filter_map(|o| doc.dereference(o).ok().and_then(|(_, o)| o.as_float().ok())).collect();
    (v.len() == 4).then(|| [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])])
}

/// (видимая область, поворот 0/90/180/270): CropBox внутри MediaBox
fn view(doc: &Document, page: ObjectId) -> ([f32; 4], i32) {
    let media = rect(doc, page, b"MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let b = rect(doc, page, b"CropBox").map_or(media, |c| [c[0].max(media[0]), c[1].max(media[1]), c[2].min(media[2]), c[3].min(media[3])]);
    let b = if b[2] - b[0] > 1.0 && b[3] - b[1] > 1.0 { b } else { media };
    let turn = inherited(doc, page, b"Rotate").and_then(|o| o.as_i64().ok()).unwrap_or(0).rem_euclid(360) as i32 / 90 * 90;
    (b, turn)
}

/// точка просмотра (доли, начало слева сверху) -> координаты страницы
pub fn to_page(b: [f32; 4], turn: i32, (u, v): (f32, f32)) -> (f32, f32) {
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    match turn {
        90 => (b[0] + v * w, b[1] + u * h),
        180 => (b[2] - u * w, b[1] + v * h),
        270 => (b[2] - v * w, b[3] - u * h),
        _ => (b[0] + u * w, b[3] - v * h),
    }
}

fn commands(strokes: &[&Stroke], b: [f32; 4], turn: i32) -> String {
    let shown_w = if turn % 180 == 0 { b[2] - b[0] } else { b[3] - b[1] };
    let mut s = format!("q\n1 J 1 j\n{:.3} w\n", (shown_w * PEN).max(0.6));
    for st in strokes {
        let c = |i: usize| st.color[i] as f32 / 255.0;
        s += &format!("{:.3} {:.3} {:.3} RG\n", c(0), c(1), c(2));
        for (i, p) in st.pts.iter().enumerate() {
            let (x, y) = to_page(b, turn, *p);
            s += &format!("{x:.2} {y:.2} {}\n", if i == 0 { "m" } else { "l" });
        }
        // одиночная точка: нулевая линия с круглым концом даёт точку
        if st.pts.len() == 1 { let (x, y) = to_page(b, turn, st.pts[0]); s += &format!("{x:.2} {y:.2} l\n"); }
        s += "S\n";
    }
    s + "Q\n"
}

/// кладёт штрихи поверх страниц и сохраняет в out
pub fn stamp(src: &Path, out: &Path, strokes: &[Stroke]) -> Result<(), Box<dyn Error>> {
    let mut doc = Document::load(src).map_err(|_| "PDF не открылся (пароль?)")?;
    if doc.is_encrypted() { return Err("PDF с паролем".into()); }
    let pages = doc.get_pages();
    // «q» перед страницей и «Q» после неё: подпись не зависит от состояния, оставленного страницей
    let open = doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
    let close = doc.add_object(Stream::new(Dictionary::new(), b"\nQ\n".to_vec()));
    let mut put = 0;
    for (n, id) in pages {
        let mine: Vec<&Stroke> = strokes.iter().filter(|s| s.page + 1 == n).collect();
        if mine.is_empty() { continue; }
        let (b, turn) = view(&doc, id);
        let ours = doc.add_object(Stream::new(Dictionary::new(), commands(&mine, b, turn).into_bytes()));
        let mut list = vec![Object::Reference(open)];
        match doc.get_dictionary(id)?.get(b"Contents").ok().cloned() {
            Some(Object::Reference(r)) => match doc.get_object(r) { Ok(Object::Array(a)) => list.extend(a.clone()), _ => list.push(Object::Reference(r)) },
            Some(Object::Array(a)) => list.extend(a),
            _ => {}
        }
        list.extend([Object::Reference(close), Object::Reference(ours)]);
        doc.get_dictionary_mut(id)?.set("Contents", Object::Array(list));
        put += 1;
    }
    if put == 0 { return Err("подписи нет".into()); }
    doc.save(out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    fn sample(path: &Path, rotate: i64) {
        let mut doc = Document::with_version("1.5");
        let pages = doc.new_object_id();
        let content = doc.add_object(Stream::new(dictionary! {}, b"0 0 100 100 re f".to_vec()));
        let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 200.into(), 400.into()], "Rotate" => rotate, "Contents" => content });
        doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }));
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", root);
        doc.save(path).unwrap();
    }

    #[test]
    fn corners_follow_rotation() {
        let b = [0.0, 0.0, 200.0, 400.0];
        // левый верхний угол просмотра при каждом повороте
        assert_eq!(to_page(b, 0, (0.0, 0.0)), (0.0, 400.0));
        assert_eq!(to_page(b, 90, (0.0, 0.0)), (0.0, 0.0));
        assert_eq!(to_page(b, 180, (0.0, 0.0)), (200.0, 0.0));
        assert_eq!(to_page(b, 270, (0.0, 0.0)), (200.0, 400.0));
        // правый нижний - противоположный
        assert_eq!(to_page(b, 0, (1.0, 1.0)), (200.0, 0.0));
        assert_eq!(to_page(b, 90, (1.0, 1.0)), (200.0, 400.0));
    }

    #[test]
    fn signs_page_and_keeps_content() {
        let dir = std::env::temp_dir().join("altring_sign");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (src, out) = (dir.join("a.pdf"), dir.join("a_signed.pdf"));
        sample(&src, 0);
        assert_eq!(page_count(&src), 1);
        stamp(&src, &out, &[Stroke { page: 0, color: [60, 140, 245], pts: vec![(0.25, 0.5), (0.5, 0.5), (0.75, 0.25)] }, Stroke { page: 0, color: [20, 20, 20], pts: vec![(0.5, 0.9)] }]).unwrap();
        let doc = Document::load(&out).unwrap();
        let (_, id) = doc.get_pages().into_iter().next().unwrap();
        let text = String::from_utf8(doc.get_page_content(id).unwrap()).unwrap();
        // старое содержимое на месте, подпись после него и в своей паре q/Q
        assert!(text.contains("0 0 100 100 re f"));
        assert!(text.contains("50.00 200.00 m") && text.contains("100.00 200.00 l") && text.contains("150.00 300.00 l"), "{text}");
        assert!(text.find("re f").unwrap() < text.find(" m").unwrap());
        assert!(text.trim_end().ends_with("Q"));
        assert_eq!(text.lines().filter(|l| *l == "q").count(), text.lines().filter(|l| *l == "Q").count());
    }

    #[test]
    fn rotated_page_maps_view_to_page() {
        let dir = std::env::temp_dir().join("altring_sign90");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (src, out) = (dir.join("a.pdf"), dir.join("b.pdf"));
        sample(&src, 90);
        stamp(&src, &out, &[Stroke { page: 0, color: [0, 0, 0], pts: vec![(0.0, 0.0), (1.0, 1.0)] }]).unwrap();
        let doc = Document::load(&out).unwrap();
        let (_, id) = doc.get_pages().into_iter().next().unwrap();
        let text = String::from_utf8(doc.get_page_content(id).unwrap()).unwrap();
        assert!(text.contains("0.00 0.00 m") && text.contains("200.00 400.00 l"), "{text}");
    }

    #[test]
    fn no_strokes_is_an_error() {
        let dir = std::env::temp_dir().join("altring_sign0");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("a.pdf");
        sample(&src, 0);
        assert!(stamp(&src, &dir.join("b.pdf"), &[]).is_err());
    }
}
