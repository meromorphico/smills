
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
pub struct AuthorizedAttachmentPaths {
    files: Mutex<HashSet<PathBuf>>,
}

impl AuthorizedAttachmentPaths {
    pub fn allow(&self, path: &Path) {
        if let Ok(canon) = path.canonicalize() {
            let mut guard = self.files.lock().unwrap_or_else(|e| e.into_inner());
            if guard.len() > 256 {
                guard.clear();
            }
            guard.insert(normalize_path_key(&canon));
        }
    }

    pub fn is_allowed(&self, path: &Path) -> Result<PathBuf, String> {
        let canon = path
            .canonicalize()
            .map_err(|e| format!("Failed to access file: {e}"))?;
        let key = normalize_path_key(&canon);
        let guard = self.files.lock().unwrap_or_else(|e| e.into_inner());
        if guard.contains(&key) {
            Ok(canon)
        } else {
            Err("File path was not authorized via file picker.".to_string())
        }
    }
}

fn normalize_path_key(p: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(p.to_string_lossy().to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        p.to_path_buf()
    }
}

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];
const VIDEO_EXTS: &[&str] = &["mp4", "webm", "mov", "mkv", "avi", "m4v"];
const AUDIO_EXTS: &[&str] = &["mp3", "wav", "ogg", "m4a", "flac", "aac", "opus"];
const TEXT_EXTS: &[&str] = &[
    "txt", "md", "csv", "tsv", "json", "jsonl", "xml", "yaml", "yml", "toml", "ini", "env",
    "log", "sql", "py", "js", "jsx", "ts", "tsx", "svelte", "vue", "html", "css", "scss", "rs",
    "go", "java", "kt", "c", "cpp", "h", "hpp", "cs", "php", "rb", "sh", "bat", "ps1",
    "gitignore", "dockerfile",
];

pub fn attachments_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = super::engine::smills_root_dir(app).join("attachments");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create attachments dir: {e}"))?;
    Ok(dir)
}

pub fn mime_for_ext(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "m4v" => "video/x-m4v",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "aac" => "audio/aac",
        "opus" => "audio/opus",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "jsonl" => "application/x-ndjson",
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "html" => "text/html",
        "css" => "text/css",
        "xml" => "application/xml",
        _ => "text/plain",
    }
}

pub fn classify_ext(ext: &str) -> Option<&'static str> {
    if IMAGE_EXTS.contains(&ext) {
        Some("image")
    } else if VIDEO_EXTS.contains(&ext) {
        Some("video")
    } else if AUDIO_EXTS.contains(&ext) {
        Some("audio")
    } else if ext == "pdf" {
        Some("pdf")
    } else if TEXT_EXTS.contains(&ext) {
        Some("text")
    } else {
        None
    }
}

fn format_size_label(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn random_hex_id() -> String {
    let mut bytes = [0u8; 8];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sanitize_filename(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("attachment");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "attachment".to_string()
    } else {
        cleaned
    }
}

fn is_utf8_text_bytes(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    let sample = &bytes[..bytes.len().min(65536)];
    if sample.contains(&0) {
        return false;
    }
    std::str::from_utf8(bytes).is_ok()
}

fn verify_attachment_storage_path(app: &AppHandle, storage_path: &str) -> Result<PathBuf, String> {
    let dir = attachments_dir(app)?
        .canonicalize()
        .map_err(|e| format!("Failed to resolve attachments directory: {e}"))?;
    let canon = Path::new(storage_path)
        .canonicalize()
        .map_err(|e| format!("Failed to access attachment file: {e}"))?;
    let dir_key = normalize_path_key(&dir);
    let file_key = normalize_path_key(&canon);
    if file_key.starts_with(&dir_key) {
        Ok(canon)
    } else {
        Err("Attachment path is outside the authorized attachments directory.".to_string())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedChatAttachment {
    pub id: String,
    pub name: String,
    pub ext: String,
    pub mime: String,
    pub kind: String,
    pub size_bytes: u64,
    pub size_label: String,
    pub storage_path: String,
    pub preview_url: Option<String>,
    pub text_content: Option<String>,
    pub line_count: Option<usize>,
}

fn build_picker_filters<'a>(
    builder: tauri_plugin_dialog::FileDialogBuilder<tauri::Wry>,
) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    let mut all_exts: Vec<&str> = Vec::new();
    all_exts.extend_from_slice(IMAGE_EXTS);
    all_exts.extend_from_slice(VIDEO_EXTS);
    all_exts.extend_from_slice(AUDIO_EXTS);
    all_exts.push("pdf");
    all_exts.extend_from_slice(TEXT_EXTS);
    builder
        .add_filter("Supported Files", &all_exts)
        .add_filter("Images", IMAGE_EXTS)
        .add_filter("Videos", VIDEO_EXTS)
        .add_filter("Audio", AUDIO_EXTS)
        .add_filter("Documents & Code", TEXT_EXTS)
}

#[tauri::command]
pub async fn pick_chat_attachment(
    app: AppHandle,
    auth: State<'_, AuthorizedAttachmentPaths>,
) -> Result<Option<String>, String> {
    let picked = tokio::task::spawn_blocking(move || {
        build_picker_filters(app.dialog().file()).blocking_pick_file()
    })
    .await
    .map_err(|e| format!("File picker failed: {e}"))?;

    let Some(file_resp) = picked else {
        return Ok(None);
    };
    let path = file_resp
        .into_path()
        .map_err(|e| format!("Invalid selected file path: {e}"))?;
    auth.allow(&path);
    Ok(Some(path.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn pick_chat_attachments(
    app: AppHandle,
    auth: State<'_, AuthorizedAttachmentPaths>,
) -> Result<Vec<String>, String> {
    let picked = tokio::task::spawn_blocking(move || {
        build_picker_filters(app.dialog().file()).blocking_pick_files()
    })
    .await
    .map_err(|e| format!("File picker failed: {e}"))?;

    let Some(files) = picked else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(files.len());
    for file_resp in files {
        let path = file_resp
            .into_path()
            .map_err(|e| format!("Invalid selected file path: {e}"))?;
        auth.allow(&path);
        out.push(path.to_string_lossy().to_string());
    }
    Ok(out)
}

#[tauri::command]
pub async fn save_chat_attachment(
    app: AppHandle,
    auth: State<'_, AuthorizedAttachmentPaths>,
    source_path: Option<String>,
    file_name: Option<String>,
    bytes_base64: Option<String>,
) -> Result<SavedChatAttachment, String> {
    let dir = attachments_dir(&app)?;
    let canon_source = if let Some(ref sp) = source_path {
        Some(auth.is_allowed(Path::new(sp))?)
    } else {
        None
    };

    tokio::task::spawn_blocking(move || {
        let id = random_hex_id();
        let orig_name = if let Some(ref name) = file_name {
            name.clone()
        } else if let Some(ref p) = canon_source {
            p.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("attachment")
                .to_string()
        } else {
            "attachment".to_string()
        };

        let safe_name = sanitize_filename(&orig_name);
        let ext = Path::new(&orig_name)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        let lower_name = orig_name.to_lowercase();
        let effective_ext = if ext.is_empty() && lower_name == "dockerfile" {
            "dockerfile".to_string()
        } else {
            ext.clone()
        };

        let dest_path = dir.join(format!("{id}_{safe_name}"));

        let size_bytes: u64;
        if let Some(ref src) = canon_source {
            let meta = std::fs::metadata(src).map_err(|e| format!("Failed to read file metadata: {e}"))?;
            size_bytes = meta.len();
            if size_bytes > 2 * 1024 * 1024 * 1024 {
                return Err("File is too large (max 2 GB).".to_string());
            }
            std::fs::copy(src, &dest_path).map_err(|e| format!("Failed to store attachment: {e}"))?;
        } else if let Some(ref raw_b64) = bytes_base64 {
            let b64_str = match raw_b64.find(";base64,") {
                Some(idx) => &raw_b64[idx + 8..],
                None => raw_b64.as_str(),
            };
            let decoded = B64
                .decode(b64_str.trim())
                .map_err(|e| format!("Invalid base64 attachment data: {e}"))?;
            size_bytes = decoded.len() as u64;
            std::fs::write(&dest_path, &decoded)
                .map_err(|e| format!("Failed to write attachment: {e}"))?;
        } else {
            return Err("Either source_path or bytes_base64 must be provided.".to_string());
        }

        let mut kind = classify_ext(&effective_ext).map(|s| s.to_string());
        if kind.is_none() {
            let probe = std::fs::read(&dest_path).map_err(|e| format!("Failed to inspect file: {e}"))?;
            if probe.len() <= 10 * 1024 * 1024 && is_utf8_text_bytes(&probe) {
                kind = Some("text".to_string());
            } else {
                let _ = std::fs::remove_file(&dest_path);
                return Err(format!("Unsupported file type: .{effective_ext}"));
            }
        }
        let kind = kind.unwrap_or_else(|| "text".to_string());
        let mime = mime_for_ext(&effective_ext).to_string();

        let mut preview_url = None;
        let mut text_content = None;
        let mut line_count = None;

        match kind.as_str() {
            "image" => {
                if size_bytes > 25 * 1024 * 1024 {
                    let _ = std::fs::remove_file(&dest_path);
                    return Err("Image is too large (max 25 MB).".to_string());
                }
                let bytes = std::fs::read(&dest_path).map_err(|e| format!("Failed to read image: {e}"))?;
                let b64 = B64.encode(&bytes);
                preview_url = Some(format!("data:{mime};base64,{b64}"));
            }
            "text" => {
                if size_bytes > 10 * 1024 * 1024 {
                    let _ = std::fs::remove_file(&dest_path);
                    return Err("Text file is too large (max 10 MB).".to_string());
                }
                let bytes = std::fs::read(&dest_path).map_err(|e| format!("Failed to read text file: {e}"))?;
                let text = String::from_utf8(bytes)
                    .map_err(|_| "File is not valid UTF-8 text.".to_string())?;
                let lines = if text.is_empty() { 0 } else { text.lines().count().max(1) };
                line_count = Some(lines);
                text_content = Some(text);
            }
            "pdf" => {
                if size_bytes > 50 * 1024 * 1024 {
                    let _ = std::fs::remove_file(&dest_path);
                    return Err("PDF is too large (max 50 MB).".to_string());
                }
                let bytes = std::fs::read(&dest_path).map_err(|e| format!("Failed to read PDF: {e}"))?;
                if let Ok(extracted) = pdf_extract::extract_text_from_mem(&bytes) {
                    let lines = if extracted.is_empty() {
                        0
                    } else {
                        extracted.lines().count().max(1)
                    };
                    line_count = Some(lines);
                    text_content = Some(extracted);
                }
            }
            "video" | "audio" => {
                if size_bytes <= 20 * 1024 * 1024 {
                    if let Ok(bytes) = std::fs::read(&dest_path) {
                        let b64 = B64.encode(&bytes);
                        preview_url = Some(format!("data:{mime};base64,{b64}"));
                    }
                }
            }
            _ => {}
        }

        Ok(SavedChatAttachment {
            id,
            name: orig_name,
            ext: effective_ext,
            mime,
            kind,
            size_bytes,
            size_label: format_size_label(size_bytes),
            storage_path: dest_path.to_string_lossy().to_string(),
            preview_url,
            text_content,
            line_count,
        })
    })
    .await
    .map_err(|e| format!("Attachment save task failed: {e}"))?
}

#[tauri::command]
pub async fn read_chat_attachment_text(
    app: AppHandle,
    storage_path: String,
) -> Result<String, String> {
    let canon = verify_attachment_storage_path(&app, &storage_path)?;
    tokio::task::spawn_blocking(move || {
        let meta = std::fs::metadata(&canon).map_err(|e| format!("Failed to read file: {e}"))?;
        if meta.len() > 25 * 1024 * 1024 {
            return Err("File is too large to preview (max 25 MB).".to_string());
        }
        let ext = canon
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if ext == "pdf" {
            let bytes = std::fs::read(&canon).map_err(|e| format!("Failed to read PDF: {e}"))?;
            pdf_extract::extract_text_from_mem(&bytes)
                .map_err(|e| format!("PDF extraction failed: {e}"))
        } else {
            std::fs::read_to_string(&canon).map_err(|e| format!("Failed to read text file: {e}"))
        }
    })
    .await
    .map_err(|e| format!("Read attachment text task failed: {e}"))?
}

#[tauri::command]
pub async fn read_chat_attachment_media_url(
    app: AppHandle,
    storage_path: String,
) -> Result<String, String> {
    let canon = verify_attachment_storage_path(&app, &storage_path)?;
    tokio::task::spawn_blocking(move || {
        let meta = std::fs::metadata(&canon).map_err(|e| format!("Failed to read file: {e}"))?;
        if meta.len() > 64 * 1024 * 1024 {
            return Err("Media file is too large for inline preview (max 64 MB).".to_string());
        }
        let ext = canon
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let mime = mime_for_ext(&ext);
        let bytes = std::fs::read(&canon).map_err(|e| format!("Failed to read media file: {e}"))?;
        let b64 = B64.encode(&bytes);
        Ok(format!("data:{mime};base64,{b64}"))
    })
    .await
    .map_err(|e| format!("Read attachment media task failed: {e}"))?
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentChunk {
    pub id: usize,
    pub source: String,
    pub content: String,
    pub start_char: usize,
    pub end_char: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct RagResult {
    pub chunks: Vec<DocumentChunk>,
    pub query: String,
    pub total_chunks: usize,
}

#[tauri::command]
pub fn chunk_document(
    content: String,
    source: String,
    chunk_size: Option<usize>,
    overlap: Option<usize>,
) -> Vec<DocumentChunk> {
    let size = chunk_size.unwrap_or(1000).clamp(100, 100_000);
    let ovlp = overlap.unwrap_or(200).min(size - 1);
    let step = (size - ovlp).max(1);
    let chars: Vec<char> = content.chars().collect();
    let mut chunks = Vec::new();
    let mut start = 0;
    let mut id = 0;

    while start < chars.len() {
        let end = (start + size).min(chars.len());
        let chunk_text: String = chars[start..end].iter().collect();

        chunks.push(DocumentChunk {
            id,
            source: source.clone(),
            content: chunk_text,
            start_char: start,
            end_char: end,
        });

        id += 1;
        if end >= chars.len() {
            break;
        }
        start += step;
    }

    chunks
}

#[tauri::command]
pub fn search_chunks(
    query: String,
    chunks: Vec<DocumentChunk>,
    top_k: Option<usize>,
) -> RagResult {
    let k = top_k.unwrap_or(3);
    let total = chunks.len();

    const STOPWORDS: &[&str] = &[
        "the", "and", "are", "was", "were", "been", "have", "has", "had", "this", "that", "these",
        "those", "with", "for", "from", "into", "what", "how", "why", "when", "who", "which",
        "your", "you", "all", "this", "how", "what", "for", "or", "if", "still", "already", "there",
        "me", "myself", "him", "her", "they", "us", "was", "be", "is",
    ];

    let query_lower = query.to_lowercase();
    let query_words: Vec<String> = query_lower
        .split_whitespace()
        .filter(|w| w.chars().count() > 2 && !STOPWORDS.contains(w))
        .map(String::from)
        .collect();

    let mut scored: Vec<(f64, DocumentChunk)> = chunks
        .into_iter()
        .map(|chunk| {
            let content_lower = chunk.content.to_lowercase();
            let mut score: f64 = query_words
                .iter()
                .map(|w| content_lower.matches(w.as_str()).count() as f64 * w.chars().count() as f64)
                .sum();

            if !query_words.is_empty() && content_lower.contains(&query_lower) {
                score += query_lower.chars().count() as f64 * 2.0;
            }

            score /= (chunk.content.chars().count() as f64).sqrt().max(1.0);
            (score, chunk)
        })
        .filter(|(score, _)| *score > 0.0)
        .collect();

    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let top_chunks: Vec<DocumentChunk> = scored
        .into_iter()
        .take(k)
        .map(|(_, c)| c)
        .collect();

    RagResult {
        chunks: top_chunks,
        query,
        total_chunks: total,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ImageData {
    pub data_url: String,
    pub size: u64,
}

#[tauri::command]
pub async fn read_file_base64(
    file_path: String,
    auth: State<'_, AuthorizedAttachmentPaths>,
) -> Result<ImageData, String> {
    const MAX_BYTES: u64 = 15 * 1024 * 1024;
    let raw_path = Path::new(&file_path);
    let canon = auth.is_allowed(raw_path)?;

    let ext = canon
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => return Err(format!("Not a supported image: .{}", ext)),
    };

    tokio::task::spawn_blocking(move || {
        let meta = std::fs::metadata(&canon).map_err(|e| format!("Failed to read file: {e}"))?;
        if meta.len() > MAX_BYTES {
            return Err("Image is too large (max 15 MB)".into());
        }
        let bytes = std::fs::read(&canon).map_err(|e| format!("Failed to read file: {e}"))?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("Image is too large (max 15 MB)".into());
        }
        let b64 = B64.encode(&bytes);
        Ok(ImageData {
            data_url: format!("data:{mime};base64,{b64}"),
            size: bytes.len() as u64,
        })
    })
    .await
    .map_err(|e| format!("Image read task failed: {e}"))?
}

#[tauri::command]
pub async fn extract_text(
    file_path: String,
    auth: State<'_, AuthorizedAttachmentPaths>,
) -> Result<String, String> {
    const MAX_DOC_BYTES: u64 = 25 * 1024 * 1024;
    let raw_path = Path::new(&file_path);
    let canon = auth.is_allowed(raw_path)?;

    let ext = canon
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    tokio::task::spawn_blocking(move || {
        let meta = std::fs::metadata(&canon).map_err(|e| format!("Failed to read file: {e}"))?;
        if meta.len() > MAX_DOC_BYTES {
            return Err("Document is too large (max 25 MB)".into());
        }
        match ext.as_str() {
            "pdf" => {
                let bytes = std::fs::read(&canon).map_err(|e| format!("Failed to read file: {e}"))?;
                pdf_extract::extract_text_from_mem(&bytes)
                    .map_err(|e| format!("PDF extraction failed: {e}"))
            }
            _ if TEXT_EXTS.contains(&ext.as_str()) => {
                std::fs::read_to_string(&canon).map_err(|e| format!("Failed to read file: {e}"))
            }
            _ => {
                let bytes = std::fs::read(&canon).map_err(|e| format!("Failed to read file: {e}"))?;
                if is_utf8_text_bytes(&bytes) {
                    String::from_utf8(bytes).map_err(|e| format!("Failed to decode UTF-8: {e}"))
                } else {
                    Err(format!("Unsupported file format: .{ext}"))
                }
            }
        }
    })
    .await
    .map_err(|e| format!("Text extraction task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_document_clamps_overlap_and_size() {
        let content = "a".repeat(250);

        let chunks = chunk_document(content, "test.txt".into(), Some(0), Some(999));
        assert!(!chunks.is_empty());
        assert_eq!(chunks[0].start_char, 0);
    }
}
