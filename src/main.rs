#![windows_subsystem = "windows"]
#![cfg_attr(not(windows), allow(dead_code))]
mod bg;
#[cfg(not(windows))]
mod cli;
mod desktop;
mod draw;
mod editor;
mod icons;
mod items;
mod media;
mod modules;
mod panel;
mod pdfshrink;
mod pdfsign;
mod photo;
mod privacy;
mod settings;
mod update;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod winrt;

fn main() {
    #[cfg(windows)]
    win::run();
    #[cfg(not(windows))]
    std::process::exit(cli::run(std::env::args().skip(1).collect()));
}
