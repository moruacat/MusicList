//! 波形包络计算：解码音频并按时间桶统计 min/max 峰值（用于精确区段选取器）
//!
//! 附带内存 + 磁盘两级缓存：同一次运行内切换曲目、或下次启动再次查看时无需重新解码。

use crate::audio::decode::TrackDecoder;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::UNIX_EPOCH;

/// 磁盘缓存原子写入的临时文件序号（避免同进程多线程同时写同一缓存时冲突）
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 每秒钟的桶数量（分辨率 5ms / 桶）
pub const BUCKETS_PER_SEC: u32 = 200;

/// 波形包络：每个桶为 (min, max)
pub type Waveform = Vec<(f32, f32)>;

/// 磁盘缓存格式版本：算法或格式变更时递增，旧缓存自动失效
const CACHE_VERSION: u32 = 1;
const CACHE_MAGIC: &[u8; 8] = b"MLWAVE01";
/// 缓存头：magic(8) + buckets_per_sec(4) + count(4) + key_hash(8)
const CACHE_HEADER_LEN: usize = 24;
/// 内存缓存上限（桶总数约 64MB）
const MEM_CACHE_MAX_BUCKETS: usize = 8_000_000;
const MEM_CACHE_MAX_ENTRIES: usize = 64;
/// 磁盘缓存目录最多保留文件数，超出时清理最旧的一半
const DISK_CACHE_MAX_FILES: usize = 400;

/// 计算整首音频的波形包络（不读缓存，直接全量解码）
pub fn compute_waveform(path: &Path, buckets_per_sec: u32) -> Result<Waveform, String> {
    let mut dec = TrackDecoder::open(path)?;
    let bps = buckets_per_sec.max(1) as f64;
    let rate = dec.sample_rate.max(1) as f64;
    let bucket_frames = ((rate / bps).max(1.0)) as usize;
    let mut out: Waveform = Vec::with_capacity(
        dec.duration
            .map(|d| ((d * bps).ceil() as usize).saturating_add(2))
            .unwrap_or(0),
    );
    let mut cur_min = 0.0f32;
    let mut cur_max = 0.0f32;
    let mut cur_frames = 0usize;

    // 直接处理交错样本，避免 to_stereo 的中间分配与多次拷贝
    macro_rules! push_frame {
        ($m:expr) => {{
            let m: f32 = $m;
            if m < cur_min {
                cur_min = m;
            }
            if m > cur_max {
                cur_max = m;
            }
            cur_frames += 1;
            if cur_frames >= bucket_frames {
                out.push((cur_min, cur_max));
                cur_min = 0.0;
                cur_max = 0.0;
                cur_frames = 0;
            }
        }};
    }

    loop {
        match dec.next_chunk() {
            Ok(None) => break,
            Ok(Some(chunk)) => {
                let ch = chunk.channels.max(1) as usize;
                let samples = &chunk.samples;
                match ch {
                    1 => {
                        for &v in samples {
                            push_frame!(v);
                        }
                    }
                    2 => {
                        let mut it = samples.chunks_exact(2);
                        for f in &mut it {
                            push_frame!((f[0] + f[1]) * 0.5);
                        }
                    }
                    _ => {
                        let mut it = samples.chunks_exact(ch);
                        for f in &mut it {
                            push_frame!((f[0] + f[1]) * 0.5);
                        }
                    }
                }
            }
            Err(_) => break,
        }
    }
    if cur_frames > 0 {
        out.push((cur_min, cur_max));
    }
    Ok(out)
}

// ---------------- 缓存键与哈希 ----------------

#[derive(Clone, PartialEq, Eq, Hash)]
struct CacheKey {
    path: PathBuf,
    len: u64,
    mtime_ns: u128,
    buckets_per_sec: u32,
}

fn cache_key(path: &Path, buckets_per_sec: u32) -> Option<CacheKey> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some(CacheKey {
        path: path.to_path_buf(),
        len: meta.len(),
        mtime_ns,
        buckets_per_sec,
    })
}

fn fnv1a(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// 64 位 FNV-1a：路径（Windows 忽略大小写）+ 文件长度 + 修改时间 + 分辨率 + 缓存版本
fn key_hash(key: &CacheKey) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    let path_str = key.path.to_string_lossy();
    let path_bytes: Vec<u8> = if cfg!(windows) {
        path_str.to_lowercase().into_bytes()
    } else {
        path_str.as_bytes().to_vec()
    };
    h = fnv1a(h, &path_bytes);
    h = fnv1a(h, &key.len.to_le_bytes());
    h = fnv1a(h, &key.mtime_ns.to_le_bytes());
    h = fnv1a(h, &key.buckets_per_sec.to_le_bytes());
    h = fnv1a(h, &CACHE_VERSION.to_le_bytes());
    h
}

// ---------------- 磁盘缓存 ----------------

fn disk_cache_dir() -> PathBuf {
    crate::persist::data_dir().join("wave_cache")
}

fn disk_cache_path(key: &CacheKey) -> PathBuf {
    disk_cache_dir().join(format!("{:016x}.wpc", key_hash(key)))
}

fn encode_waveform(key: &CacheKey, wave: &Waveform) -> Vec<u8> {
    let count = wave.len().min(u32::MAX as usize) as u32;
    let mut buf = Vec::with_capacity(CACHE_HEADER_LEN + count as usize * 8);
    buf.extend_from_slice(CACHE_MAGIC);
    buf.extend_from_slice(&key.buckets_per_sec.to_le_bytes());
    buf.extend_from_slice(&count.to_le_bytes());
    buf.extend_from_slice(&key_hash(key).to_le_bytes());
    for (lo, hi) in wave.iter().take(count as usize) {
        buf.extend_from_slice(&lo.to_le_bytes());
        buf.extend_from_slice(&hi.to_le_bytes());
    }
    buf
}

fn decode_waveform(key: &CacheKey, bytes: &[u8]) -> Option<Waveform> {
    if bytes.len() < CACHE_HEADER_LEN || &bytes[0..8] != CACHE_MAGIC {
        return None;
    }
    let bps = u32::from_le_bytes(bytes[8..12].try_into().ok()?);
    let count = u32::from_le_bytes(bytes[12..16].try_into().ok()?) as usize;
    let hash = u64::from_le_bytes(bytes[16..24].try_into().ok()?);
    if bps != key.buckets_per_sec || hash != key_hash(key) {
        return None;
    }
    if bytes.len() != CACHE_HEADER_LEN + count * 8 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for chunk in bytes[CACHE_HEADER_LEN..].chunks_exact(8) {
        let lo = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let hi = f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        out.push((lo, hi));
    }
    Some(out)
}

fn load_disk(key: &CacheKey) -> Option<Waveform> {
    let bytes = std::fs::read(disk_cache_path(key)).ok()?;
    decode_waveform(key, &bytes)
}

fn save_disk(key: &CacheKey, wave: &Waveform) {
    let dir = disk_cache_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let buf = encode_waveform(key, wave);
    let final_path = disk_cache_path(key);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = final_path.with_extension(format!("tmp{}_{}", std::process::id(), seq));
    if std::fs::write(&tmp_path, &buf).is_err() {
        let _ = std::fs::remove_file(&tmp_path);
        return;
    }
    if std::fs::rename(&tmp_path, &final_path).is_err() {
        let _ = std::fs::remove_file(&tmp_path);
        return;
    }
    prune_disk_cache(&dir);
}

fn prune_disk_cache(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(Option<std::time::SystemTime>, PathBuf)> = Vec::new();
    for e in rd.flatten() {
        let Ok(md) = e.metadata() else { continue };
        if md.is_file() {
            files.push((md.modified().ok(), e.path()));
        }
    }
    if files.len() <= DISK_CACHE_MAX_FILES {
        return;
    }
    files.sort_by_key(|(t, _)| *t);
    let remove_n = files.len() - DISK_CACHE_MAX_FILES / 2;
    for (_, p) in files.into_iter().take(remove_n) {
        let _ = std::fs::remove_file(p);
    }
}

// ---------------- 内存缓存 ----------------

struct MemCache {
    map: HashMap<CacheKey, Arc<Waveform>>,
    order: VecDeque<CacheKey>,
    buckets: usize,
}

static WAVE_MEM_CACHE: OnceLock<Mutex<MemCache>> = OnceLock::new();

fn mem_cache() -> &'static Mutex<MemCache> {
    WAVE_MEM_CACHE.get_or_init(|| {
        Mutex::new(MemCache {
            map: HashMap::new(),
            order: VecDeque::new(),
            buckets: 0,
        })
    })
}

fn mem_get(key: &CacheKey) -> Option<Arc<Waveform>> {
    let mut cache = mem_cache().lock().ok()?;
    let wave = cache.map.get(key).cloned()?;
    if let Some(pos) = cache.order.iter().position(|k| k == key) {
        if let Some(k) = cache.order.remove(pos) {
            cache.order.push_back(k);
        }
    }
    Some(wave)
}

fn mem_insert(key: CacheKey, wave: Arc<Waveform>) {
    let Ok(mut cache) = mem_cache().lock() else {
        return;
    };
    if let Some(old) = cache.map.remove(&key) {
        cache.buckets = cache.buckets.saturating_sub(old.len());
    }
    if let Some(pos) = cache.order.iter().position(|k| *k == key) {
        cache.order.remove(pos);
    }
    cache.buckets += wave.len();
    cache.map.insert(key.clone(), wave);
    cache.order.push_back(key);
    while cache.map.len() > MEM_CACHE_MAX_ENTRIES || cache.buckets > MEM_CACHE_MAX_BUCKETS {
        let Some(old_key) = cache.order.pop_front() else {
            break;
        };
        if let Some(old) = cache.map.remove(&old_key) {
            cache.buckets = cache.buckets.saturating_sub(old.len());
        }
    }
}

// ---------------- 对外接口 ----------------

/// 读取已缓存的波形（内存优先，其次磁盘）；未命中或文件已变更返回 None，不触发解码
pub fn cached_waveform(path: &Path, buckets_per_sec: u32) -> Option<Arc<Waveform>> {
    let key = cache_key(path, buckets_per_sec)?;
    if let Some(w) = mem_get(&key) {
        return Some(w);
    }
    let wave = Arc::new(load_disk(&key)?);
    mem_insert(key, Arc::clone(&wave));
    Some(wave)
}

/// 缓存优先获取波形；未命中时全量解码计算并写入内存与磁盘缓存
pub fn waveform_or_compute(path: &Path, buckets_per_sec: u32) -> Result<Arc<Waveform>, String> {
    if let Some(w) = cached_waveform(path, buckets_per_sec) {
        return Ok(w);
    }
    let wave = Arc::new(compute_waveform(path, buckets_per_sec)?);
    if let Some(key) = cache_key(path, buckets_per_sec) {
        save_disk(&key, &wave);
        mem_insert(key, Arc::clone(&wave));
    }
    Ok(wave)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_wav(path: &Path, freq: f32, seconds: f32, rate: u32) {
        let frames = (seconds * rate as f32) as usize;
        let data_len = frames * 2 * 2;
        let mut buf = Vec::with_capacity(44 + data_len);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
        buf.extend_from_slice(b"WAVEfmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&rate.to_le_bytes());
        buf.extend_from_slice(&(rate * 4).to_le_bytes());
        buf.extend_from_slice(&4u16.to_le_bytes());
        buf.extend_from_slice(&16u16.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&(data_len as u32).to_le_bytes());
        for i in 0..frames {
            let t = i as f32 / rate as f32;
            let v = (2.0 * std::f32::consts::PI * freq * t).sin() * 0.5;
            let s = (v * 32767.0) as i16;
            buf.extend_from_slice(&s.to_le_bytes());
            buf.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(path, buf).unwrap();
    }

    #[test]
    fn waveform_buckets_and_peaks() {
        let dir = std::env::temp_dir().join("musiclist-wave-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wave.wav");
        write_wav(&path, 440.0, 0.5, 48000);
        let wave = compute_waveform(&path, BUCKETS_PER_SEC).unwrap();
        // 0.5 秒 × 200 桶/秒 = 100 桶
        assert!(
            wave.len() >= 98 && wave.len() <= 102,
            "桶数量 = {}",
            wave.len()
        );
        let max_peak = wave.iter().map(|(_, hi)| *hi).fold(0.0f32, f32::max);
        let min_peak = wave.iter().map(|(lo, _)| *lo).fold(0.0f32, f32::min);
        assert!((max_peak - 0.5).abs() < 0.05, "最大峰值 = {max_peak}");
        assert!((min_peak + 0.5).abs() < 0.05, "最小峰值 = {min_peak}");
    }

    /// 桶边界与峰值方向：0.25s 对应 50 桶，每桶包含以 0 为中心的峰值
    #[test]
    fn waveform_bucket_count_precise() {
        let dir = std::env::temp_dir().join("musiclist-wave-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wave-buckets.wav");
        write_wav(&path, 1000.0, 0.25, 48000);
        let wave = compute_waveform(&path, BUCKETS_PER_SEC).unwrap();
        assert_eq!(wave.len(), 50, "0.25s × 200 桶/秒 = 50 桶");
        assert!(wave.iter().all(|(lo, hi)| *lo <= 0.0 && *hi >= 0.0));
        assert!(wave.iter().any(|(_, hi)| *hi > 0.4));
    }

    /// 缓存序列化往返 + 键校验（不依赖真实数据目录）
    #[test]
    fn cache_encode_decode_roundtrip() {
        let dir = std::env::temp_dir().join("musiclist-wave-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wave.wav");
        write_wav(&path, 440.0, 0.5, 48000);
        let key = cache_key(&path, BUCKETS_PER_SEC).unwrap();
        let wave = compute_waveform(&path, BUCKETS_PER_SEC).unwrap();
        let bytes = encode_waveform(&key, &wave);
        let decoded = decode_waveform(&key, &bytes).unwrap();
        assert_eq!(decoded, wave);
        // 分辨率不匹配 / 数据截断 / 魔数错误都视为未命中
        let wrong_bps = CacheKey {
            buckets_per_sec: 100,
            ..key.clone()
        };
        assert!(decode_waveform(&wrong_bps, &bytes).is_none());
        assert!(decode_waveform(&key, &bytes[..bytes.len() - 1]).is_none());
        let mut bad = bytes.clone();
        bad[0] = b'X';
        assert!(decode_waveform(&key, &bad).is_none());
        // 文件元信息变化（长度/时间）后哈希变化，旧缓存失效
        let mut changed = key.clone();
        changed.mtime_ns = changed.mtime_ns.wrapping_add(1);
        assert_ne!(key_hash(&key), key_hash(&changed));
    }
}
