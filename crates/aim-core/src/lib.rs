//! AIM's core: installing AppImages with desktop integration, uninstalling them,
//! and updating them from a GitHub release or a URL. No Tauri in here; the shell
//! and the dev server only forward commands to [`Session::handle`].

mod api;
mod appimage;
mod desktop;
mod error;
mod integration;
mod manifest;
mod paths;
mod system;
mod update;

pub use api::Session;
pub use error::{Error, Result};
pub use paths::Paths;
