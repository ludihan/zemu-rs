#[forbid(unsafe_code)]
mod app;
#[forbid(unsafe_code)]
mod audio;
#[forbid(unsafe_code)]
mod config;
#[forbid(unsafe_code)]
mod downloader;
#[forbid(unsafe_code)]
mod gamepad;
mod gpu;
#[forbid(unsafe_code)]
mod gui;
#[forbid(unsafe_code)]
mod input;
mod libretro;
#[forbid(unsafe_code)]
mod netplay;
#[forbid(unsafe_code)]
mod rewind;
#[forbid(unsafe_code)]
mod video;

use app::App;
use clap::Parser;
use std::path::PathBuf;
use winit::event_loop::{ControlFlow, EventLoop};

#[derive(Parser, Debug)]
#[command(name = "zemu", version, about = "Retro 16-bit styled Libretro Frontend")]
pub struct CliArgs {
    /// Path to a libretro core shared library (.so / .dll / .dylib)
    #[arg(short = 'L', long = "core")]
    pub core_path: Option<PathBuf>,

    /// Optional ROM / content file to load
    pub rom_path: Option<PathBuf>,
}

fn main() {
    let cli = CliArgs::parse();
    let event_loop = EventLoop::new().expect("failed to create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new(cli);
    let _ = event_loop.run_app(&mut app);
}
