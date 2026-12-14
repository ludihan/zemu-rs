use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct CheatEntry {
    pub code: String,
    pub description: String,
    pub enabled: bool,
}

pub fn save_cheats_to_file(path: &Path, cheats: &[CheatEntry]) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut out = String::new();
    for c in cheats {
        let flag = if c.enabled { "1" } else { "0" };
        out.push_str(&format!("{}|{}|{}\n", flag, c.code, c.description));
    }
    let _ = fs::write(path, out);
}

pub fn load_cheats_from_file(path: &Path) -> Option<Vec<CheatEntry>> {
    let contents = fs::read_to_string(path).ok()?;
    let mut out = Vec::new();
    for line in contents.lines() {
        let mut parts = line.splitn(3, '|');
        if let (Some(flag), Some(code), Some(desc)) = (parts.next(), parts.next(), parts.next()) {
            out.push(CheatEntry {
                code: code.to_string(),
                description: desc.to_string(),
                enabled: flag == "1",
            });
        }
    }
    Some(out)
}
