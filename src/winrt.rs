//! встроенные возможности Windows 10/11: просмотр страниц PDF (Windows.Data.Pdf) и распознавание текста (Windows.Media.Ocr); ничего скачивать не нужно
use crate::privacy::Word;
use image::RgbaImage;
use std::path::Path;
use windows::{
    core::HSTRING,
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat},
    Media::Ocr::OcrEngine,
    Storage::{StorageFile, Streams::{DataReader, DataWriter, InMemoryRandomAccessStream}},
    Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
};

type Res<T> = windows::core::Result<T>;

/// у рабочего потока своей инициализации COM нет; «уже инициализировано иначе» не мешает
fn com() { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } }

fn to_bytes(stream: &InMemoryRandomAccessStream) -> Res<Vec<u8>> {
    let size = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.get()?;
    let mut buf = vec![0u8; size as usize];
    reader.ReadBytes(&mut buf)?;
    Ok(buf)
}

/// страница PDF (с нуля) как картинка шириной width: так же, как её видит Windows
pub fn pdf_page(path: &Path, index: u32, width: u32) -> Result<RgbaImage, String> {
    com();
    let go = || -> Res<Vec<u8>> {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.get()?;
        let doc = PdfDocument::LoadFromFileAsync(&file)?.get()?;
        let page = doc.GetPage(index.min(doc.PageCount()?.saturating_sub(1)))?;
        let opts = PdfPageRenderOptions::new()?;
        opts.SetDestinationWidth(width)?;
        let stream = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&stream, &opts)?.get()?;
        to_bytes(&stream)
    };
    let bytes = go().map_err(|e| e.message())?;
    image::load_from_memory(&bytes).map(|i| i.to_rgba8()).map_err(|e| e.to_string())
}

/// строки слов с рамками в пикселях картинки; Err - в Windows нет языка для распознавания
pub fn ocr(img: &RgbaImage) -> Result<Vec<Vec<Word>>, String> {
    com();
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .or_else(|_| OcrEngine::TryCreateFromLanguage(&windows::Globalization::Language::CreateLanguage(&HSTRING::from("en-US"))?))
        .map_err(|_| "нет языка OCR в Windows".to_string())?;
    // слишком большую картинку движок не берёт: уменьшаем, рамки потом возвращаем обратно
    let limit = OcrEngine::MaxImageDimension().unwrap_or(2600).max(1);
    let k = (limit as f32 / img.width().max(img.height()) as f32).min(1.0);
    let small;
    let src = if k < 1.0 { small = image::imageops::resize(img, (img.width() as f32 * k) as u32, (img.height() as f32 * k) as u32, image::imageops::FilterType::Triangle); &small } else { img };
    let mut png = std::io::Cursor::new(Vec::new());
    src.write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let go = || -> Res<Vec<Vec<Word>>> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(png.get_ref())?;
        writer.StoreAsync()?.get()?;
        writer.DetachStream()?;
        stream.Seek(0)?;
        let bitmap = BitmapDecoder::CreateAsync(&stream)?.get()?.GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied)?.get()?;
        let result = engine.RecognizeAsync(&bitmap)?.get()?;
        let mut lines = Vec::new();
        for line in result.Lines()? {
            let mut words = Vec::new();
            for w in line.Words()? {
                let r = w.BoundingRect()?;
                words.push(Word { text: w.Text()?.to_string(), x: r.X / k, y: r.Y / k, w: r.Width / k, h: r.Height / k });
            }
            lines.push(words);
        }
        Ok(lines)
    };
    go().map_err(|e| e.message())
}
