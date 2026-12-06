
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tauri::AppHandle;

use super::engine::{collect_split_shard_paths, resolve_model_path};

#[derive(Debug, Clone, Serialize)]
pub struct VramEstimate {
    pub file_name: String,
    pub file_mb: u64,

    pub weights_mb: u64,

    pub kv_cache_mb: f64,

    pub overhead_mb: f64,
    pub total_mb: f64,
    pub ctx: u32,
    pub batch: u32,
    pub n_layers: Option<u64>,
    pub n_embd: Option<u64>,

    pub heads: Option<String>,

    pub context_length: Option<u64>,

    pub metadata_ok: bool,
}

#[derive(Default, Clone)]
pub(crate) struct GgufMeta {
    pub(crate) arch: Option<String>,
    n_layers: Option<u64>,
    n_embd: Option<u64>,
    n_heads: Option<u64>,
    n_heads_kv: Option<u64>,
    head_dim: Option<u64>,
    context_length: Option<u64>,
}

pub fn is_engram_arch(arch: Option<&str>) -> bool {
    let Some(a) = arch else {
        return false;
    };
    let lower = a.trim().to_ascii_lowercase();
    lower == "qwen4exp" || lower.starts_with("qwen4")
}

fn rd_u8(r: &mut impl Read) -> std::io::Result<u8> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b)?;
    Ok(b[0])
}
fn rd_i8(r: &mut impl Read) -> std::io::Result<i8> {
    Ok(rd_u8(r)? as i8)
}
fn rd_u16(r: &mut impl Read) -> std::io::Result<u16> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b)?;
    Ok(u16::from_le_bytes(b))
}
fn rd_i16(r: &mut impl Read) -> std::io::Result<i16> {
    Ok(rd_u16(r)? as i16)
}
fn rd_u32(r: &mut impl Read) -> std::io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}
fn rd_u64(r: &mut impl Read) -> std::io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}
fn rd_i32(r: &mut impl Read) -> std::io::Result<i32> {
    Ok(rd_u32(r)? as i32)
}
fn rd_i64(r: &mut impl Read) -> std::io::Result<i64> {
    Ok(rd_u64(r)? as i64)
}

fn rd_int_as_u64(r: &mut impl Read, vtype: u32) -> std::io::Result<Option<u64>> {
    match vtype {
        0 => Ok(Some(rd_u8(r)? as u64)),
        1 => Ok(u64::try_from(rd_i8(r)?).ok()),
        2 => Ok(Some(rd_u16(r)? as u64)),
        3 => Ok(u64::try_from(rd_i16(r)?).ok()),
        4 => Ok(Some(rd_u32(r)? as u64)),
        5 => Ok(u64::try_from(rd_i32(r)?).ok()),
        10 => Ok(Some(rd_u64(r)?)),
        11 => Ok(u64::try_from(rd_i64(r)?).ok()),
        _ => Ok(None),
    }
}

fn is_int_vtype(vtype: u32) -> bool {
    matches!(vtype, 0 | 1 | 2 | 3 | 4 | 5 | 10 | 11)
}

fn scalar_size(vtype: u32) -> Option<u64> {
    match vtype {
        0 | 1 | 7 => Some(1),
        2 | 3 => Some(2),
        4 | 5 | 6 => Some(4),
        10 | 11 | 12 => Some(8),
        _ => None,
    }
}

fn seek_skip<R: Read + Seek>(r: &mut R, bytes: u64) -> std::io::Result<()> {
    let offset = i64::try_from(bytes)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "seek overflow"))?;
    r.seek(SeekFrom::Current(offset))?;
    Ok(())
}

fn rd_str(r: &mut impl Read) -> std::io::Result<String> {
    let len = rd_u64(r)? as usize;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).to_string())
}

fn skip_value<R: Read + Seek>(r: &mut R, vtype: u32) -> std::io::Result<()> {
    if let Some(size) = scalar_size(vtype) {
        return seek_skip(r, size);
    }
    match vtype {
        8 => {
            let len = rd_u64(r)?;
            seek_skip(r, len)?;
        }
        9 => {
            let elem = rd_u32(r)?;
            let count = rd_u64(r)?;
            if let Some(size) = scalar_size(elem) {
                let total = count
                    .checked_mul(size)
                    .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "array size overflow"))?;
                seek_skip(r, total)?;
            } else if elem == 8 {
                for _ in 0..count {
                    let len = rd_u64(r)?;
                    seek_skip(r, len)?;
                }
            } else if elem == 9 {
                for _ in 0..count {
                    skip_value(r, 9)?;
                }
            } else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "bad array elem type",
                ));
            }
        }
        _ => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "bad value type",
            ));
        }
    }
    Ok(())
}

fn read_gguf_meta(path: &Path) -> Result<GgufMeta, String> {
    let file = File::open(path).map_err(|e| format!("open failed: {}", e))?;
    let mut r = BufReader::new(file);

    let mut magic = [0u8; 4];
    r.read_exact(&mut magic)
        .map_err(|e| format!("read failed: {}", e))?;
    if &magic != b"GGUF" {
        return Err("not a GGUF file (bad magic)".into());
    }

    let _version = rd_u32(&mut r).map_err(|e| format!("read failed: {}", e))?;
    let _tensor_count = rd_u64(&mut r).map_err(|e| format!("read failed: {}", e))?;
    let kv_count = rd_u64(&mut r).map_err(|e| format!("read failed: {}", e))?;

    let mut meta = GgufMeta::default();
    let io_err = |e: std::io::Error| format!("read failed: {}", e);

    for _ in 0..kv_count {
        let key = rd_str(&mut r).map_err(io_err)?;
        let vtype = rd_u32(&mut r).map_err(io_err)?;

        if is_int_vtype(vtype) {
            if let Some(v) = rd_int_as_u64(&mut r, vtype).map_err(io_err)? {
                match key.as_str() {
                    k if k.ends_with(".block_count") => meta.n_layers = Some(v),
                    k if k.ends_with(".embedding_length") => meta.n_embd = Some(v),
                    k if k.ends_with(".attention.head_count") => meta.n_heads = Some(v),
                    k if k.ends_with(".attention.head_count_kv") => meta.n_heads_kv = Some(v),
                    k if k.ends_with(".attention.key_length") => meta.head_dim = Some(v),
                    k if k.ends_with(".context_length") => meta.context_length = Some(v),
                    _ => {}
                }
            }
        } else if vtype == 8 {
            if key == "general.architecture" {
                meta.arch = Some(rd_str(&mut r).map_err(io_err)?);
            } else {
                skip_value(&mut r, 8).map_err(io_err)?;
            }
        } else if vtype == 9 && key.ends_with(".attention.head_count_kv") {
            let elem = rd_u32(&mut r).map_err(io_err)?;
            let count = rd_u64(&mut r).map_err(io_err)?;
            if is_int_vtype(elem) {
                let mut max_kv: Option<u64> = None;
                for _ in 0..count {
                    if let Some(v) = rd_int_as_u64(&mut r, elem).map_err(io_err)? {
                        if v > 0 {
                            max_kv = Some(max_kv.map_or(v, |cur| cur.max(v)));
                        }
                    }
                }
                if max_kv.is_some() {
                    meta.n_heads_kv = max_kv;
                }
            } else if let Some(size) = scalar_size(elem) {
                let total = count
                    .checked_mul(size)
                    .ok_or_else(|| "read failed: array size overflow".to_string())?;
                seek_skip(&mut r, total).map_err(io_err)?;
            } else if elem == 8 {
                for _ in 0..count {
                    let len = rd_u64(&mut r).map_err(io_err)?;
                    seek_skip(&mut r, len).map_err(io_err)?;
                }
            } else if elem == 9 {
                for _ in 0..count {
                    skip_value(&mut r, 9).map_err(io_err)?;
                }
            } else {
                return Err("read failed: bad array elem type".into());
            }
        } else {
            skip_value(&mut r, vtype).map_err(io_err)?;
        }

        let arch = meta.arch.clone().unwrap_or_default();
        let complete = !arch.is_empty()
            && meta.n_layers.is_some()
            && meta.n_embd.is_some()
            && meta.n_heads.is_some()
            && meta.head_dim.is_some()
            && meta.context_length.is_some()
            && meta.n_heads_kv.is_some()
            && key.starts_with(&format!("{}.", arch))
            && key.len() > arch.len() + 1
            && {
                let suffix = &key[arch.len() + 1..];
                matches!(
                    suffix,
                    "block_count"
                        | "embedding_length"
                        | "attention.head_count"
                        | "attention.head_count_kv"
                        | "attention.key_length"
                        | "context_length"
                )
            };
        if complete {
            break;
        }
    }

    Ok(meta)
}

static GGUF_META_CACHE: OnceLock<Mutex<HashMap<PathBuf, GgufMeta>>> = OnceLock::new();
static SHARD_SIZE_CACHE: OnceLock<Mutex<HashMap<PathBuf, u64>>> = OnceLock::new();

pub(crate) fn get_cached_gguf_meta(path: &Path) -> Result<GgufMeta, String> {
    let cache = GGUF_META_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(meta) = guard.get(path) {
            return Ok(meta.clone());
        }
    }
    let meta = read_gguf_meta(path)?;
    if let Ok(mut guard) = cache.lock() {
        guard.insert(path.to_path_buf(), meta.clone());
    }
    Ok(meta)
}

fn get_cached_total_bytes(path: &Path) -> u64 {
    let cache = SHARD_SIZE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(&bytes) = guard.get(path) {
            return bytes;
        }
    }
    let total_bytes: u64 = collect_split_shard_paths(path)
        .into_iter()
        .filter_map(|p| std::fs::metadata(p).ok())
        .map(|m| m.len())
        .sum();
    if total_bytes > 0 {
        if let Ok(mut guard) = cache.lock() {
            guard.insert(path.to_path_buf(), total_bytes);
        }
    }
    total_bytes
}

pub fn estimate_vram_for_path(path: &Path, ctx: u32, batch: u32) -> (u64, Option<u64>, f64) {
    let shards = collect_split_shard_paths(path);
    let total_bytes: u64 = if shards.len() >= 2 {
        shards
            .iter()
            .filter_map(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .sum()
    } else {
        get_cached_total_bytes(path)
    };
    let total_mb = total_bytes / (1024 * 1024);
    let meta = get_cached_gguf_meta(path);
    let metadata_ok = meta.is_ok();
    let meta = meta.unwrap_or_default();

    let file_mb = if is_engram_arch(meta.arch.as_deref()) {
        if shards.len() >= 2 {
            let primary_bytes = std::fs::metadata(&shards[0]).map(|m| m.len()).unwrap_or(0);
            let non_primary_mb = total_mb.saturating_sub(primary_bytes / (1024 * 1024));
            let engram_offload_mb = non_primary_mb.min(total_mb * 45 / 100);
            total_mb.saturating_sub(engram_offload_mb)
        } else {
            total_mb * 60 / 100
        }
    } else {
        total_mb
    };

    if metadata_ok {
        let layers = meta.n_layers.unwrap_or(0) as f64;
        let embd = meta.n_embd.unwrap_or(0) as f64;
        let heads_q = meta.n_heads.unwrap_or(1).max(1);
        let head_dim = meta
            .head_dim
            .map(|k| (k / heads_q).max(1))
            .unwrap_or(if heads_q > 0 { (embd as u64 / heads_q).max(1) } else { 1 }) as f64;
        let heads_kv = meta.n_heads_kv.filter(|v| *v > 0).unwrap_or(heads_q);
        let kv_per_token_bytes = 2.0 * layers * (heads_kv as f64) * head_dim * 2.0;
        let kv_fp16 = kv_per_token_bytes * ctx as f64 / (1024.0 * 1024.0);
        let kv = if ctx >= 32_768 { kv_fp16 * 0.52 } else { kv_fp16 };
        let overhead = 192.0 + (batch as f64 * embd * 4.0) / (1024.0 * 1024.0);
        (file_mb, meta.n_layers, kv + overhead)
    } else {
        (file_mb, None, 256.0)
    }
}

#[tauri::command]
pub async fn estimate_vram(
    app: AppHandle,
    file_name: String,
    ctx: u32,
    batch: u32,
) -> Result<VramEstimate, String> {
    tokio::task::spawn_blocking(move || {
        let path = resolve_model_path(&app, &file_name)?;

        let total_bytes = get_cached_total_bytes(&path);
        let file_mb = if total_bytes > 0 {
            total_bytes / (1024 * 1024)
        } else {
            std::fs::metadata(&path)
                .map_err(|e| format!("stat failed: {}", e))?
                .len()
                / (1024 * 1024)
        };

        let meta = get_cached_gguf_meta(&path);
    let metadata_ok = meta.is_ok();
    let meta = meta.unwrap_or_default();

    let (kv_cache_mb, overhead_mb, n_layers, n_embd, heads) = if metadata_ok {
        let layers = meta.n_layers.unwrap_or(0) as f64;
        let embd = meta.n_embd.unwrap_or(0) as f64;
        let heads_q = meta.n_heads.unwrap_or(1).max(1);
        let head_dim = meta
            .head_dim
            .map(|k| (k / heads_q).max(1))
            .unwrap_or(if heads_q > 0 { (embd as u64 / heads_q).max(1) } else { 1 }) as f64;
        let heads_kv = meta.n_heads_kv.filter(|v| *v > 0).unwrap_or(heads_q);

        let kv_per_token_bytes = 2.0 * layers * (heads_kv as f64) * head_dim * 2.0;
        let kv = kv_per_token_bytes * ctx as f64 / (1024.0 * 1024.0);

        let overhead = 192.0 + (batch as f64 * embd * 4.0) / (1024.0 * 1024.0);

        (
            kv,
            overhead,
            meta.n_layers,
            meta.n_embd,
            Some(format!("{} / {}", heads_q, heads_kv)),
        )
    } else {
        (0.0, 256.0, None, None, None)
    };

    let total_mb = file_mb as f64 + kv_cache_mb + overhead_mb;

        Ok(VramEstimate {
            file_name,
            file_mb,
            weights_mb: file_mb,
            kv_cache_mb,
            overhead_mb,
            total_mb,
            ctx,
            batch,
            n_layers,
            n_embd,
            heads,
            context_length: meta.context_length,
            metadata_ok,
        })
    })
    .await
    .map_err(|e| format!("estimate_vram task failed: {}", e))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn push_str(buf: &mut Vec<u8>, s: &str) {
        buf.extend_from_slice(&(s.len() as u64).to_le_bytes());
        buf.extend_from_slice(s.as_bytes());
    }

    fn build_qwen4exp_gguf(ctx_as_u64: bool) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"GGUF");
        buf.extend_from_slice(&3u32.to_le_bytes());
        buf.extend_from_slice(&0u64.to_le_bytes());
        buf.extend_from_slice(&4u64.to_le_bytes());

        push_str(&mut buf, "general.architecture");
        buf.extend_from_slice(&8u32.to_le_bytes());
        push_str(&mut buf, "qwen4exp");

        push_str(&mut buf, "tokenizer.ggml.tokens");
        buf.extend_from_slice(&9u32.to_le_bytes());
        buf.extend_from_slice(&8u32.to_le_bytes());
        buf.extend_from_slice(&3u64.to_le_bytes());
        push_str(&mut buf, "<unk>");
        push_str(&mut buf, "<s>");
        push_str(&mut buf, "</s>");

        push_str(&mut buf, "qwen4exp.attention.head_count_kv");
        buf.extend_from_slice(&9u32.to_le_bytes());
        buf.extend_from_slice(&4u32.to_le_bytes());
        buf.extend_from_slice(&4u64.to_le_bytes());
        for v in [0u32, 0, 0, 2] {
            buf.extend_from_slice(&v.to_le_bytes());
        }

        push_str(&mut buf, "qwen4exp.context_length");
        if ctx_as_u64 {
            buf.extend_from_slice(&10u32.to_le_bytes());
            buf.extend_from_slice(&262144u64.to_le_bytes());
        } else {
            buf.extend_from_slice(&4u32.to_le_bytes());
            buf.extend_from_slice(&262144u32.to_le_bytes());
        }

        buf
    }

    #[test]
    fn parses_qwen4exp_gguf_v3_after_arrays() {
        for (idx, as_u64) in [false, true].into_iter().enumerate() {
            let path = std::env::temp_dir().join(format!(
                "smills_test_qwen4exp_{}_{}.gguf",
                std::process::id(),
                idx
            ));
            let mut f = File::create(&path).unwrap();
            f.write_all(&build_qwen4exp_gguf(as_u64)).unwrap();
            drop(f);

            let meta = read_gguf_meta(&path).unwrap();
            let _ = std::fs::remove_file(&path);

            assert_eq!(meta.arch.as_deref(), Some("qwen4exp"));
            assert_eq!(meta.context_length, Some(262144));
            assert_eq!(meta.n_heads_kv, Some(2));
        }
    }
}
