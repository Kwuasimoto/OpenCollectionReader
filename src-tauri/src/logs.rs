//! Log file access for the UI. The pane shows the tail of the same file
//! tauri-plugin-log writes, so what you see is what is on disk.

use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub const FILE_STEM: &str = "opencollectionreader";
const TAIL_BYTES: u64 = 64 * 1024;

fn file_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_log_dir().map_err(|e| e.to_string())?;
    Ok(dir.join(format!("{FILE_STEM}.log")))
}

/// Last `n` lines of `text`, in file order.
pub fn tail_lines(text: &str, n: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].iter().map(|s| s.to_string()).collect()
}

/// Reads at most the last `max_bytes` of the file. Drops the first line when
/// the read started mid-file, since it is almost certainly partial.
fn read_tail(path: &PathBuf, max_bytes: u64) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let start = len.saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(match (start > 0, text.find('\n')) {
        (true, Some(i)) => text[i + 1..].to_string(),
        _ => text.into_owned(),
    })
}

#[tauri::command]
pub fn log_tail(app: AppHandle, lines: usize) -> Result<Vec<String>, String> {
    let path = file_path(&app)?;
    match read_tail(&path, TAIL_BYTES) {
        Ok(text) => Ok(tail_lines(&text, lines)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("read {}: {e}", path.display())),
    }
}

#[tauri::command]
pub fn log_path(app: AppHandle) -> Result<String, String> {
    Ok(file_path(&app)?.display().to_string())
}

/// One line per level, so the file → pane path can be checked by hand.
#[tauri::command]
pub fn log_test() {
    log::debug!("debug: test line");
    log::info!("info: test line");
    log::warn!("warn: test line");
    log::error!("error: test line");
}

#[cfg(test)]
mod tests {
    use super::tail_lines;

    #[test]
    fn returns_last_n_lines_in_order() {
        assert_eq!(tail_lines("a\nb\nc\nd\n", 2), vec!["c", "d"]);
    }

    #[test]
    fn returns_everything_when_fewer_than_n() {
        assert_eq!(tail_lines("a\nb", 5), vec!["a", "b"]);
    }

    #[test]
    fn empty_input_gives_empty_vec() {
        assert!(tail_lines("", 3).is_empty());
    }
}
