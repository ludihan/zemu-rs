use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const THUMB_W: usize = 48;
pub const THUMB_H: usize = 42;

/// Extract the first matching ROM from a `.zip` archive when a core doesn't natively handle `.zip`.
pub fn maybe_extract_zip(
    rom_path: &Path,
    save_dir: &Path,
    valid_extensions: &[String],
    block_extract: bool,
    need_fullpath: bool,
) -> Result<Option<(PathBuf, Vec<u8>)>, String> {
    let is_zip = rom_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if !is_zip || block_extract || valid_extensions.iter().any(|e| e == "zip") {
        return Ok(None);
    }
    let file = fs::File::open(rom_path).map_err(|e| format!("OPEN ZIP FAILED: {}", e))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("INVALID ZIP ARCHIVE: {}", e))?;

    let mut chosen_idx: Option<usize> = None;
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_lowercase();
            let ext = Path::new(&name)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");
            if valid_extensions.is_empty() || valid_extensions.iter().any(|v| v == ext) {
                chosen_idx = Some(i);
                break;
            }
            if chosen_idx.is_none() {
                chosen_idx = Some(i);
            }
        }
    }
    let idx = chosen_idx.ok_or_else(|| "ZIP CONTAINS NO ROM".to_string())?;
    let mut entry = archive
        .by_index(idx)
        .map_err(|e| format!("ZIP ENTRY ERR: {}", e))?;
    let inner_name = Path::new(entry.name())
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| "rom.bin".into());
    let mut bytes = Vec::new();
    entry
        .read_to_end(&mut bytes)
        .map_err(|e| format!("ZIP EXTRACT ERR: {}", e))?;

    let extract_dir = save_dir.join(".extracted");
    let extracted_path = extract_dir.join(inner_name);
    if need_fullpath {
        let _ = fs::create_dir_all(&extract_dir);
        fs::write(&extracted_path, &bytes)
            .map_err(|e| format!("WRITE EXTRACTED ROM ERR: {}", e))?;
    }
    Ok(Some((extracted_path, bytes)))
}

/// Save a tiny 48x42 RGB24 thumbnail alongside a save state slot.
pub fn save_thumbnail_rgb24(path: &Path, frame: &[u32], w: usize, h: usize) {
    if w == 0 || h == 0 || frame.len() < w * h {
        return;
    }
    let mut rgb = Vec::with_capacity(THUMB_W * THUMB_H * 3);
    for ty in 0..THUMB_H {
        let sy = (ty * h) / THUMB_H;
        for tx in 0..THUMB_W {
            let sx = (tx * w) / THUMB_W;
            let p = frame[sy * w + sx];
            rgb.push(((p >> 16) & 0xFF) as u8);
            rgb.push(((p >> 8) & 0xFF) as u8);
            rgb.push((p & 0xFF) as u8);
        }
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, &rgb);
}

pub fn load_thumbnail_xrgb(path: &Path) -> Option<Vec<u32>> {
    let bytes = fs::read(path).ok()?;
    if bytes.len() != THUMB_W * THUMB_H * 3 {
        return None;
    }
    let mut out = Vec::with_capacity(THUMB_W * THUMB_H);
    for px in bytes.chunks_exact(3) {
        out.push(((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32));
    }
    Some(out)
}
