use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopMenu {
    Quick,
    Game,
    Config,
    Cheat,
    Netplay,
    Misc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadMode {
    Rom,
    Core,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Load(LoadMode),
    CoreDownloader,
    PickState,
    DiskControl,
    ConfigInput,
    ConfigVideo,
    ConfigSound,
    ConfigSpeed,
    ConfigOptions,
    ConfigPaths,
    CheatAdd,
    CheatBrowse,
    CheatSearch,
    GuiOpt,
    CoreInfo,
    CoreOptions,
    MiscKeys,
    About,
    Netplay,
}

#[derive(Debug, Clone, Copy)]
pub struct GuiWindow {
    pub kind: WindowKind,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone)]
pub enum GuiAction {
    ResumeGame,
    LoadCore(PathBuf),
    LoadRom(PathBuf),
    LoadRecent(PathBuf, Option<PathBuf>),
    ResetGame,
    UnloadCore,
    SaveState(u8),
    LoadState(u8),
    SelectState(u8),
    ApplyVideo,
    ToggleFullscreen,
    ApplyAudio,
    SaveConfig,
    NetplayHost(u16),
    NetplayJoin(String),
    NetplayDisconnect,
    Quit,
    Osd(String),
}

pub fn window_default_size(kind: WindowKind) -> (i32, i32) {
    match kind {
        WindowKind::Load(_) => (238, 182),
        WindowKind::CoreDownloader => (238, 184),
        WindowKind::PickState => (224, 108),
        WindowKind::DiskControl => (186, 84),
        WindowKind::ConfigInput => (216, 146),
        WindowKind::ConfigVideo => (216, 174),
        WindowKind::ConfigSound => (180, 72),
        WindowKind::ConfigSpeed => (168, 74),
        WindowKind::ConfigOptions => (180, 76),
        WindowKind::ConfigPaths => (228, 134),
        WindowKind::CheatAdd => (192, 88),
        WindowKind::CheatBrowse => (212, 132),
        WindowKind::CheatSearch => (224, 158),
        WindowKind::GuiOpt => (212, 166),
        WindowKind::CoreInfo => (204, 96),
        WindowKind::CoreOptions => (228, 156),
        WindowKind::MiscKeys => (192, 128),
        WindowKind::About => (178, 92),
        WindowKind::Netplay => (212, 108),
    }
}

pub fn window_min_size(kind: WindowKind) -> (i32, i32) {
    match kind {
        WindowKind::Load(_) => (184, 116),
        WindowKind::CoreDownloader => (190, 126),
        WindowKind::CoreOptions => (176, 92),
        WindowKind::CheatBrowse => (164, 88),
        WindowKind::ConfigPaths => (168, 132),
        other => window_default_size(other),
    }
}

pub fn window_title(kind: WindowKind) -> &'static str {
    match kind {
        WindowKind::Load(LoadMode::Rom) => "LOAD GAME",
        WindowKind::Load(LoadMode::Core) => "LOAD LIBRETRO CORE",
        WindowKind::CoreDownloader => "CORE DOWNLOADER",
        WindowKind::PickState => "PICK STATE",
        WindowKind::DiskControl => "DISC CONTROL",
        WindowKind::ConfigInput => "INPUT DEVICE",
        WindowKind::ConfigVideo => "VIDEO CONFIG",
        WindowKind::ConfigSound => "SOUND CONFIG",
        WindowKind::ConfigSpeed => "SPEED CONFIG",
        WindowKind::ConfigOptions => "OPTIONS",
        WindowKind::ConfigPaths => "PATHS CONFIG",
        WindowKind::CheatAdd => "ADD CHEAT",
        WindowKind::CheatBrowse => "BROWSE CHEATS",
        WindowKind::CheatSearch => "CHEAT SEARCH",
        WindowKind::GuiOpt => "GUI OPTIONS",
        WindowKind::CoreInfo => "CORE INFO",
        WindowKind::CoreOptions => "CORE OPTIONS",
        WindowKind::MiscKeys => "MISC KEYS",
        WindowKind::About => "ABOUT ZEMU",
        WindowKind::Netplay => "NETPLAY",
    }
}
