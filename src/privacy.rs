//! «Без меток»: слова, найденные OCR, проверяются на личные данные (почта, телефоны, номера карт и машин), и такие места закрываются мозаикой
use image::RgbaImage;

/// слово с рамкой в пикселях картинки
#[derive(Clone, Debug)]
pub struct Word { pub text: String, pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

pub type Box4 = (f32, f32, f32, f32);

fn digits(s: &str) -> usize { s.chars().filter(|c| c.is_ascii_digit()).count() }
fn letters(s: &str) -> usize { s.chars().filter(|c| c.is_alphabetic()).count() }

/// слово из цифр и знаков номера: «+7», «(999)», «123-45-67»
fn numeric(s: &str) -> bool { digits(s) > 0 && s.chars().all(|c| c.is_ascii_digit() || "+-()./,:".contains(c)) }

fn plate(s: &str) -> bool {
    let n = s.chars().count();
    (5..=10).contains(&n) && s.chars().all(|c| c.is_alphanumeric()) && digits(s) >= 3 && letters(s) >= 1
}

fn mail_or_link(s: &str) -> bool {
    let low = s.to_lowercase();
    low.contains('@') || low.starts_with("http") || low.starts_with("www.")
}

/// слово-подсказка перед секретом: «Пароль:», «token», «PIN»
fn secret_label(s: &str) -> bool {
    let low = s.trim().trim_end_matches([':', '=', '-']).to_lowercase();
    ["пароль", "пароли", "password", "passwd", "pass", "pwd", "token", "токен", "secret", "секрет", "key", "ключ", "pin", "пин", "api", "код", "code"].contains(&low.as_str())
}

/// длинная «каша» из букв разного регистра, цифр и знаков: похоже на пароль или ключ
fn looks_secret(s: &str) -> bool {
    let n = s.chars().count();
    if n < 10 || mail_or_link(s) { return false; }
    let (up, lo) = (s.chars().any(|c| c.is_uppercase()), s.chars().any(|c| c.is_lowercase()));
    let sym = s.chars().any(|c| !c.is_alphanumeric());
    digits(s) >= 2 && letters(s) >= 3 && ((up && lo) || sym)
}

/// какие слова строки закрыть
fn pick(line: &[Word]) -> Vec<bool> {
    let mut hide = vec![false; line.len()];
    for (i, w) in line.iter().enumerate() {
        let t = w.text.trim();
        if looks_secret(t) { hide[i] = true; }
        // «Пароль: xxxx» - закрывается слово после подсказки (двоеточие и знак равенства пропускаются)
        if secret_label(t) {
            if let Some(j) = (i + 1..line.len()).find(|&j| !matches!(line[j].text.trim(), ":" | "=" | "-" | "—")) { hide[j] = true; }
        }
        if mail_or_link(t) {
            hide[i] = true;
            // OCR иногда режет адрес на части: «имя @ почта.ру»
            if t.starts_with('@') && i > 0 { hide[i - 1] = true; }
            if t.ends_with('@') && i + 1 < line.len() { hide[i + 1] = true; }
        }
        if digits(t) >= 5 && numeric(t) || plate(t) { hide[i] = true; }
    }
    // номер телефона или карты: подряд идущие числовые слова, всего не меньше шести цифр
    let mut i = 0;
    while i < line.len() {
        if !numeric(line[i].text.trim()) { i += 1; continue; }
        let mut j = i;
        let mut total = 0;
        while j < line.len() && numeric(line[j].text.trim()) { total += digits(&line[j].text); j += 1; }
        if j - i >= 2 && total >= 6 { for h in &mut hide[i..j] { *h = true; } }
        i = j;
    }
    hide
}

/// по каждому слову каждой строки: личные данные или нет (для подсветки в редакторе)
pub fn flags(lines: &[Vec<Word>]) -> Vec<Vec<bool>> { lines.iter().map(|l| pick(l)).collect() }

/// рамки, которые нужно закрыть; соседние слова одной строки сливаются в одну рамку
pub fn sensitive(lines: &[Vec<Word>]) -> Vec<Box4> {
    let mut out = Vec::new();
    for line in lines {
        let hide = pick(line);
        let mut i = 0;
        while i < line.len() {
            if !hide[i] { i += 1; continue; }
            let mut j = i;
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, 0.0f32, 0.0f32);
            while j < line.len() && hide[j] {
                let w = &line[j];
                x0 = x0.min(w.x); y0 = y0.min(w.y); x1 = x1.max(w.x + w.w); y1 = y1.max(w.y + w.h);
                j += 1;
            }
            let pad = (y1 - y0) * 0.18;
            out.push((x0 - pad, y0 - pad, x1 - x0 + 2.0 * pad, y1 - y0 + 2.0 * pad));
            i = j;
        }
    }
    out
}

/// мозаика поверх рамки: крупные квадраты среднего цвета, прочитать нельзя
pub fn pixelate(img: &mut RgbaImage, r: Box4) {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let (x0, y0) = ((r.0.floor() as i32).clamp(0, iw), (r.1.floor() as i32).clamp(0, ih));
    let (x1, y1) = (((r.0 + r.2).ceil() as i32).clamp(0, iw), ((r.1 + r.3).ceil() as i32).clamp(0, ih));
    let cell = ((r.3 / 2.0) as i32).max(8);
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let (xe, ye) = ((x + cell).min(x1), (y + cell).min(y1));
            let (mut sum, mut n) = ([0u32; 4], 0u32);
            for yy in y..ye { for xx in x..xe { let p = img.get_pixel(xx as u32, yy as u32).0; for k in 0..4 { sum[k] += p[k] as u32; } n += 1; } }
            if n > 0 {
                let avg = image::Rgba([(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, (sum[3] / n) as u8]);
                for yy in y..ye { for xx in x..xe { img.put_pixel(xx as u32, yy as u32, avg); } }
            }
            x = xe;
        }
        y = (y + cell).min(y1);
        if y == y1 { break; }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn passwords_are_found() {
        let line = |v: &[&str]| v.iter().enumerate().map(|(i, t)| Word { text: t.to_string(), x: i as f32 * 50.0, y: 0.0, w: 40.0, h: 12.0 }).collect::<Vec<_>>();
        let l = line(&["Пароль:", "qwerty", "логин", "admin"]);
        assert_eq!(super::pick(&l), vec![false, true, false, false]);
        let l = line(&["token", "=", "abc"]);
        assert_eq!(super::pick(&l), vec![false, false, true]);
        let l = line(&["ключ", "Xk9fT2mQpL7zA1"]);
        assert_eq!(super::pick(&l), vec![false, true]);
        let l = line(&["обычное", "предложение", "здесь"]);
        assert_eq!(super::pick(&l), vec![false, false, false]);
    }

    use super::*;
    fn line(words: &[&str]) -> Vec<Word> { words.iter().enumerate().map(|(i, t)| Word { text: (*t).into(), x: i as f32 * 100.0, y: 10.0, w: 90.0, h: 30.0 }).collect() }

    #[test]
    fn finds_personal_data() {
        // почта, телефон из частей, номер карты, номер машины
        assert_eq!(sensitive(&[line(&["Пишите", "ivan@mail.ru", "сегодня"])]).len(), 1);
        let phone = sensitive(&[line(&["Тел", "+7", "(999)", "123-45-67"])]);
        assert_eq!(phone.len(), 1);
        assert!(phone[0].2 > 250.0, "три слова в одной рамке");
        assert_eq!(sensitive(&[line(&["1234", "5678", "9012", "3456"])]).len(), 1);
        assert_eq!(sensitive(&[line(&["А123ВС77"])]).len(), 1);
        assert_eq!(sensitive(&[line(&["12.05.2024"])]).len(), 1);
    }

    #[test]
    fn leaves_ordinary_text() {
        assert!(sensitive(&[line(&["Привет", "мир", "2024", "Win11", "MP3", "3.14", "год"])]).is_empty());
        // отдельное четырёхзначное число (год, цена) остаётся
        assert!(sensitive(&[line(&["Цена", "1500", "руб"])]).is_empty());
    }

    #[test]
    fn split_email_is_covered() {
        let r = sensitive(&[line(&["имя", "@", "почта.ру"])]);
        assert_eq!(r.len(), 1);
    }

    #[test]
    fn mosaic_stays_inside_the_box() {
        let mut img = RgbaImage::from_fn(200, 100, |x, y| image::Rgba([(x * 5 % 256) as u8, (y * 9 % 256) as u8, ((x + y) % 256) as u8, 255]));
        let before = img.clone();
        pixelate(&mut img, (40.0, 30.0, 80.0, 30.0));
        let mut changed_inside = false;
        for (x, y, p) in img.enumerate_pixels() {
            let inside = (40..120).contains(&x) && (30..60).contains(&y);
            if !inside { assert_eq!(p, before.get_pixel(x, y), "({x},{y}) вне рамки изменился"); } else if p != before.get_pixel(x, y) { changed_inside = true; }
        }
        assert!(changed_inside);
        // рамка у края и за краем не падает
        pixelate(&mut img, (-20.0, -20.0, 60.0, 40.0));
        pixelate(&mut img, (190.0, 90.0, 60.0, 40.0));
    }
}
