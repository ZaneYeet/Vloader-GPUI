#![deny(warnings)]

pub mod binaries;
pub mod downloader;
pub mod inspect;
pub mod process;
pub mod search;
pub mod storage;
pub mod system;
pub mod types;
pub mod updater;
pub mod win32;

pub use types::*;

pub fn core_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
