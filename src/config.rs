use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuiEffect {
    Snow,
    Water,
    Burn,
    Smoke,
    None,
}

impl GuiEffect {
    pub fn name(&self) -> &'static str {
        match self {
            GuiEffect::Snow => "SNOW",
            GuiEffect::Water => "WATER",
            GuiEffect::Burn => "BURN",
            GuiEffect::Smoke => "SMOKE",
            GuiEffect::None => "NONE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoFilter {
    None,
    Scanlines25,
    Scanlines50,
    Scanlines100,
    Interpolation,
    Scale2x,
    SuperEagle,
    CrtPhosphor,
    Greyscale,
}

impl VideoFilter {
    pub fn name(&self) -> &'static str {
        match self {
            VideoFilter::None => "NONE",
            VideoFilter::Scanlines25 => "SCANLINES 25%",
            VideoFilter::Scanlines50 => "SCANLINES 50%",
            VideoFilter::Scanlines100 => "SCANLINES 100%",
            VideoFilter::Interpolation => "INTERPOLATION",
            VideoFilter::Scale2x => "SCALE2X (EPX)",
            VideoFilter::SuperEagle => "SUPEREAGLE",
            VideoFilter::CrtPhosphor => "CRT PHOSPHOR",
            VideoFilter::Greyscale => "GREYSCALE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AspectRatio {
    FourThree,
    EightSeven,
    SixteenNine,
    Stretch,
}

impl AspectRatio {
    pub fn name(&self) -> &'static str {
        match self {
            AspectRatio::FourThree => "4:3",
            AspectRatio::EightSeven => "8:7",
            AspectRatio::SixteenNine => "16:9",
            AspectRatio::Stretch => "STRETCH",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyBindings {
    pub up: String,
    pub down: String,
    pub left: String,
    pub right: String,
    pub a: String,
    pub b: String,
    pub x: String,
    pub y: String,
    pub l: String,
    pub r: String,
    pub l2: String,
    pub r2: String,
    pub l3: String,
    pub r3: String,
    pub start: String,
    pub select: String,
    // Player 2 default bindings
    pub p2_up: String,
    pub p2_down: String,
    pub p2_left: String,
    pub p2_right: String,
    pub p2_a: String,
    pub p2_b: String,
    pub p2_x: String,
    pub p2_y: String,
    pub p2_l: String,
    pub p2_r: String,
    pub p2_start: String,
    pub p2_select: String,
}

impl Default for KeyBindings {
    fn default() -> Self {
        // Classic default keybindings + extended RetroPad & P2
        Self {
            up: "ArrowUp".into(),
            down: "ArrowDown".into(),
            left: "ArrowLeft".into(),
            right: "ArrowRight".into(),
            a: "KeyX".into(),
            b: "KeyZ".into(),
            x: "KeyS".into(),
            y: "KeyA".into(),
            l: "KeyD".into(),
            r: "KeyC".into(),
            l2: "KeyQ".into(),
            r2: "KeyW".into(),
            l3: "Digit1".into(),
            r3: "Digit2".into(),
            start: "Enter".into(),
            select: "ShiftRight".into(),
            p2_up: "KeyI".into(),
            p2_down: "KeyK".into(),
            p2_left: "KeyJ".into(),
            p2_right: "KeyL".into(),
            p2_a: "KeyO".into(),
            p2_b: "KeyU".into(),
            p2_x: "KeyP".into(),
            p2_y: "KeyH".into(),
            p2_l: "KeyY".into(),
            p2_r: "KeyN".into(),
            p2_start: "NumpadEnter".into(),
            p2_select: "KeyM".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GuiOptions {
    pub theme_version: u32,
    pub effect: GuiEffect,
    pub shadow: bool,
    pub transparent: bool,
    pub custom_cursor: bool,
    pub show_clock: bool,
    // Classic RGB window tint sliders (0..31)
    pub win_r: u8,
    pub win_g: u8,
    pub win_b: u8,
    // Classic RGB title bar sliders (0..31)
    pub title_r: u8,
    pub title_g: u8,
    pub title_b: u8,
    // Background effect tint (0..31)
    pub bg_r: u8,
    pub bg_g: u8,
    pub bg_b: u8,
}

impl Default for GuiOptions {
    fn default() -> Self {
        Self {
            theme_version: 2,
            effect: GuiEffect::Snow,
            shadow: true,
            transparent: false,
            custom_cursor: true,
            show_clock: true,
            win_r: 4,
            win_g: 4,
            win_b: 23,
            title_r: 14,
            title_g: 14,
            title_b: 18,
            bg_r: 10,
            bg_g: 7,
            bg_b: 22,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoOptions {
    pub scale: u32,
    pub fullscreen: bool,
    pub aspect_ratio: AspectRatio,
    pub filter: VideoFilter,
    pub show_fps: bool,
}

impl Default for VideoOptions {
    fn default() -> Self {
        Self {
            scale: 3,
            fullscreen: false,
            aspect_ratio: AspectRatio::FourThree,
            filter: VideoFilter::None,
            show_fps: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoundOptions {
    pub enabled: bool,
    pub volume: u8, // 0..100
}

impl Default for SoundOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: 85,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeedOptions {
    pub fast_forward_multiplier: u32,
    pub throttle: bool,
    pub auto_save_sram: bool,
    pub pause_on_focus_loss: bool,
    pub rewind_enabled: bool,
}

impl Default for SpeedOptions {
    fn default() -> Self {
        Self {
            fast_forward_multiplier: 4,
            throttle: true,
            auto_save_sram: true,
            pause_on_focus_loss: false,
            rewind_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentEntry {
    pub label: String,
    pub core_path: String,
    pub rom_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathsConfig {
    pub rom_dir: String,
    pub core_dir: String,
    pub save_dir: String,
    pub system_dir: String,
    pub last_core: String,
    pub buildbot_url: String,
}

impl Default for PathsConfig {
    fn default() -> Self {
        let base = default_data_dir();
        let rom_dir = std::env::current_dir()
            .unwrap_or_else(|_| base.clone())
            .to_string_lossy()
            .to_string();
        let core_dir = base.join("cores").to_string_lossy().to_string();
        let save_dir = base.join("saves").to_string_lossy().to_string();
        let system_dir = base.join("system").to_string_lossy().to_string();
        Self {
            rom_dir,
            core_dir,
            save_dir,
            system_dir,
            last_core: String::new(),
            buildbot_url: "https://buildbot.libretro.com/nightly".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub gui: GuiOptions,
    pub video: VideoOptions,
    pub sound: SoundOptions,
    pub speed: SpeedOptions,
    pub paths: PathsConfig,
    pub keys: KeyBindings,
    pub recent: Vec<RecentEntry>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            gui: GuiOptions::default(),
            video: VideoOptions::default(),
            sound: SoundOptions::default(),
            speed: SpeedOptions::default(),
            paths: PathsConfig::default(),
            keys: KeyBindings::default(),
            recent: Vec::new(),
        }
    }
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("zemu");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home).join(".config").join("zemu");
        }
    }
    PathBuf::from("zemu_data")
}

pub fn config_path() -> PathBuf {
    default_data_dir().join("zemu.cfg")
}

impl Config {
    pub fn load() -> Self {
        let path = config_path();
        if let Ok(contents) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = toml::from_str::<Config>(&contents) {
                if cfg.gui.theme_version < 2 {
                    let def = GuiOptions::default();
                    cfg.gui.theme_version = def.theme_version;
                    cfg.gui.win_r = def.win_r;
                    cfg.gui.win_g = def.win_g;
                    cfg.gui.win_b = def.win_b;
                    cfg.gui.title_r = def.title_r;
                    cfg.gui.title_g = def.title_g;
                    cfg.gui.title_b = def.title_b;
                    cfg.gui.bg_r = def.bg_r;
                    cfg.gui.bg_g = def.bg_g;
                    cfg.gui.bg_b = def.bg_b;
                    cfg.gui.transparent = def.transparent;
                    cfg.save();
                }
                cfg.ensure_dirs();
                return cfg;
            }
        }
        let cfg = Config::default();
        cfg.ensure_dirs();
        cfg
    }

    pub fn save(&self) {
        let path = config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(toml_str) = toml::to_string_pretty(self) {
            let _ = fs::write(path, toml_str);
        }
    }

    pub fn push_recent(&mut self, label: String, core_path: String, rom_path: Option<String>) {
        self.recent
            .retain(|r| !(r.core_path == core_path && r.rom_path == rom_path));
        self.recent.insert(
            0,
            RecentEntry {
                label,
                core_path,
                rom_path,
            },
        );
        self.recent.truncate(8);
    }

    pub fn ensure_dirs(&self) {
        for dir in [&self.paths.core_dir, &self.paths.save_dir, &self.paths.system_dir] {
            if !dir.is_empty() {
                let _ = fs::create_dir_all(Path::new(dir));
            }
        }
    }
}
