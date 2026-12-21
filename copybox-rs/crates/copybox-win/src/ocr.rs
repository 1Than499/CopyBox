use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use copybox_core::database::DatabaseService;
use windows::Globalization::Language;
use windows::Graphics::Imaging::BitmapDecoder;
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

static OCR_GATE: Mutex<()> = Mutex::new(());

/// Clean extra spaces that Windows.Media.Ocr inserts between adjacent CJK characters
/// while preserving normal spaces between Latin words.
pub fn clean_cjk_ocr_spaces(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() && ch != '\n' && ch != '\r' {
            let prev_cjk = out.chars().next_back().is_some_and(is_cjk);
            let mut j = i;
            while j < chars.len() && chars[j].is_whitespace() && chars[j] != '\n' && chars[j] != '\r'
            {
                j += 1;
            }
            let next_cjk = j < chars.len() && is_cjk(chars[j]);
            if prev_cjk && next_cjk {
                i = j;
                continue;
            }
            out.push(' ');
            i = j;
        } else {
            out.push(ch);
            i += 1;
        }
    }
    out.trim().to_string()
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3000..=0x303F | 0xFF00..=0xFFEF)
}

/// Runs WinRT Windows.Media.Ocr strictly on a fresh MTA worker thread (never deadlocks STA UI!)
pub fn recognize_image_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() || bytes.len() > 32 * 1024 * 1024 {
        return String::new();
    }
    let data = bytes.to_vec();
    let _guard = OCR_GATE.lock().unwrap_or_else(|e| e.into_inner());

    std::thread::spawn(move || -> String {
        let _com = crate::clipboard::ComThreadGuard::enter();
        recognize_in_mta(&data).unwrap_or_default()
    })
    .join()
    .unwrap_or_default()
}

pub fn recognize_image_file(path: &Path) -> String {
    let Ok(meta) = fs::metadata(path) else {
        return String::new();
    };
    if meta.len() == 0 || meta.len() > 32 * 1024 * 1024 {
        return String::new();
    }
    match fs::read(path) {
        Ok(bytes) => recognize_image_bytes(&bytes),
        Err(_) => String::new(),
    }
}

fn recognize_in_mta(bytes: &[u8]) -> windows::core::Result<String> {
    let ras = InMemoryRandomAccessStream::new()?;
    let out = ras.GetOutputStreamAt(0)?;
    let writer = DataWriter::CreateDataWriter(&out)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.get()?;
    writer.FlushAsync()?.get()?;
    ras.Seek(0)?;

    let decoder = BitmapDecoder::CreateAsync(&ras)?.get()?;
    let max_dim = OcrEngine::MaxImageDimension()?;
    if decoder.PixelWidth()? > max_dim || decoder.PixelHeight()? > max_dim {
        return Ok(String::new());
    }
    let bitmap = decoder.GetSoftwareBitmapAsync()?.get()?;

    let engine = match OcrEngine::TryCreateFromUserProfileLanguages() {
        Ok(e) => e,
        Err(_) => {
            let langs = OcrEngine::AvailableRecognizerLanguages()?;
            let mut chosen: Option<Language> = None;
            let count = langs.Size()?;
            for idx in 0..count {
                if let Ok(lang) = langs.GetAt(idx) {
                    if lang
                        .LanguageTag()?
                        .to_string()
                        .to_ascii_lowercase()
                        .starts_with("zh")
                    {
                        chosen = Some(lang);
                        break;
                    }
                    if chosen.is_none() {
                        chosen = Some(lang);
                    }
                }
            }
            match chosen {
                Some(l) => OcrEngine::TryCreateFromLanguage(&l)?,
                None => return Ok(String::new()),
            }
        }
    };

    let result = engine.RecognizeAsync(&bitmap)?.get()?;
    let mut lines = Vec::new();
    let ocr_lines = result.Lines()?;
    for idx in 0..ocr_lines.Size()? {
        if let Ok(line) = ocr_lines.GetAt(idx) {
            let txt = line.Text()?.to_string();
            let cleaned = clean_cjk_ocr_spaces(&txt);
            if !cleaned.is_empty() {
                lines.push(cleaned);
            }
        }
    }
    Ok(lines.join("\n"))
}

pub fn backfill_missing_ocr<F>(
    db: &DatabaseService,
    cancel: &Arc<AtomicBool>,
    mut on_progress: F,
) -> usize
where
    F: FnMut(usize, usize),
{
    let items = db.get_images_missing_ocr(200).unwrap_or_default();
    let total = items.len();
    let mut updated = 0usize;
    for (idx, it) in items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        on_progress(idx + 1, total);
        let p = Path::new(&it.full_image_path);
        if !p.exists() {
            continue;
        }
        let txt = recognize_image_file(p);
        if !txt.is_empty() {
            let _ = db.update_item_ocr_text(it.id, &txt);
            updated += 1;
        }
    }
    updated
}
