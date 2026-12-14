use crate::config::default_data_dir;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct CoreOption {
    pub key: String,
    pub description: String,
    pub values: Vec<String>,
    pub selected: usize,
}

pub fn core_options_path(slug: &str) -> PathBuf {
    default_data_dir()
        .join("core_options")
        .join(format!("{}.toml", slug))
}

pub fn load_saved_options(slug: &str) -> BTreeMap<String, String> {
    if slug.is_empty() {
        return BTreeMap::new();
    }
    fs::read_to_string(core_options_path(slug))
        .ok()
        .and_then(|s| toml::from_str::<BTreeMap<String, String>>(&s).ok())
        .unwrap_or_default()
}

pub fn save_options(slug: &str, options: &[CoreOption]) {
    if slug.is_empty() || options.is_empty() {
        return;
    }
    let mut map = BTreeMap::new();
    for opt in options {
        if let Some(val) = opt.values.get(opt.selected) {
            map.insert(opt.key.clone(), val.clone());
        }
    }
    let path = core_options_path(slug);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(s) = toml::to_string_pretty(&map) {
        let _ = fs::write(path, s);
    }
}
