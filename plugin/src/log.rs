use std::io::Write as _;
use std::path::PathBuf;

/// `ogc-cloth.log` in the plugin's own folder, begun anew at every start.
pub struct Log(PathBuf);

impl Log {
    pub fn new(folder: &std::path::Path) -> Log {
        let at = folder.join("ogc-cloth.log");
        let _ = std::fs::rename(&at, folder.join("ogc-cloth.old.log"));
        Log(at)
    }

    pub fn say(&self, text: &str) {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&self.0) {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let _ = writeln!(f, "{:02}:{:02}:{:02}Z {text}", t / 3600 % 24, t / 60 % 60, t % 60);
        }
    }
}
