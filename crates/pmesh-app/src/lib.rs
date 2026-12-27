//! The app: an egui interface over `pmesh-core`. Only `web` knows about the browser, so everything else,
//! the interface included, is tested natively.

mod app;
mod display;
mod grab;
mod panels;
mod platform;
mod render;
#[cfg(any(test, target_arch = "wasm32"))]
mod selftest;
mod strings;
#[cfg(test)]
mod tests;
mod theme;
mod viewport;
#[cfg(target_arch = "wasm32")]
mod web;

pub use app::App;
pub use platform::{Inbox, IncomingFile, Platform};
