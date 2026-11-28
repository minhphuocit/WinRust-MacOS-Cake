//! Per-user configuration. No installer, service, registry writes or elevation.
use std::{fs, io::{self, Read, Write}, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};
const MAX_BYTES: usize = 256 * 1024;
static SEQ: AtomicU64 = AtomicU64::new(0);

pub fn directory() -> io::Result<PathBuf> {
    let p = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        .filter(|p| p.is_absolute()).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA unavailable"))?;
    Ok(p.join("WinRustRebuild"))
}

pub(crate) fn file(name: &str) -> io::Result<PathBuf> {
    if !matches!(name, "lang.txt" | "style.txt" | "colors.txt" | "bar-opacity.txt" | "themes.txt") {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "unknown config file"));
    }
    Ok(directory()?.join(name))
}

pub(crate) fn read_text(path: &Path) -> io::Result<String> {
    let mut data = Vec::new();
    fs::File::open(path)?.take(MAX_BYTES as u64 + 1).read_to_end(&mut data)?;
    if data.len() > MAX_BYTES { return Err(io::Error::new(io::ErrorKind::InvalidData, "configuration too large")); }
    String::from_utf8(data).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Atomic replacement of a single file in the same directory. No arbitrary path accepted by public CLI.
pub(crate) fn write_text(path: &Path, text: &str) -> io::Result<()> {
    if text.len() > MAX_BYTES { return Err(io::Error::new(io::ErrorKind::InvalidInput, "configuration too large")); }
    let dir = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing config directory"))?;
    fs::create_dir_all(dir)?;
    for _ in 0..64 {
        let temp = dir.join(format!(".wr-{}-{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
        let mut f = match fs::OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let result = f.write_all(text.as_bytes()).and_then(|_| f.sync_all());
        drop(f);
        let result = result.and_then(|_| fs::rename(&temp, path));
        if result.is_err() { let _ = fs::remove_file(&temp); }
        return result;
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "could not allocate temporary file"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_name_is_rejected_before_path_resolution() {
        assert!(file("../style.txt").is_err());
    }
    #[test]
    fn bounded_and_atomic_roundtrip() {
        let p = std::env::temp_dir().join(format!("winrust-test-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&p).unwrap();
        let f = p.join("style.txt");
        write_text(&f, "normal").unwrap();
        write_text(&f, "ruby").unwrap();
        assert_eq!(read_text(&f).unwrap(), "ruby");
        assert!(write_text(&f, &"x".repeat(MAX_BYTES + 1)).is_err());
        assert_eq!(read_text(&f).unwrap(), "ruby");
        fs::write(&f, vec![b'a'; MAX_BYTES+1]).unwrap();
        assert!(read_text(&f).is_err());
        fs::remove_file(&f).unwrap();
        fs::remove_dir(&p).unwrap();
    }
}
