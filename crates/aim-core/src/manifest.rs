//! `manifest.json`: every installed app and every file AIM created for it, so an
//! uninstall deletes exactly those files and nothing else.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::update::UpdateSource;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub apps: Vec<InstalledApp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    /// From the `.desktop` file name; names the files AIM creates.
    pub id: String,
    pub name: String,
    pub comment: Option<String>,
    /// Used to guess the configuration folder; Electron apps name it like the window class.
    pub startup_wm_class: Option<String>,
    /// The release tag of the last update. AppImages carry no reliable version of their own.
    pub version: Option<String>,
    pub appimage: PathBuf,
    pub desktop_file: PathBuf,
    pub icon: Option<PathBuf>,
    pub bin_link: Option<PathBuf>,
    pub launch: LaunchOptions,
    pub update_source: Option<UpdateSource>,
    /// The raw `.upd_info` section of the installed file, if it has one.
    pub embedded_update_info: Option<String>,
    /// What the source offered at the last install or update: the release tag, or the
    /// URL's ETag or Last-Modified. A different value means an update is available.
    pub remote_marker: Option<String>,
    pub sha256: String,
    /// Seconds since the Unix epoch.
    pub installed_at: u64,
    pub updated_at: Option<u64>,
}

/// Flags written into every `Exec=` line of the app's `.desktop` file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchOptions {
    /// Electron apps fail without it where AppArmor restricts user namespaces (Ubuntu 24.04+).
    pub no_sandbox: bool,
    /// Runs without FUSE, for runtimes that need a libfuse2 the system lacks.
    pub extract_and_run: bool,
}

impl Manifest {
    /// An empty manifest if the file does not exist yet.
    pub fn load(file: &Path) -> Result<Manifest> {
        let text = match fs::read_to_string(file) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Manifest::default());
            }
            Err(source) => {
                return Err(Error::Io {
                    context: format!("reading {}", file.display()),
                    source,
                });
            }
        };
        serde_json::from_str(&text).map_err(|source| Error::InvalidJson {
            what: file.display().to_string(),
            source,
        })
    }

    /// Writes a temporary file and renames it, so a crash never leaves half a manifest.
    pub fn save(&self, file: &Path) -> Result<()> {
        let dir = file.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(dir).map_err(Error::io(format!("creating {}", dir.display())))?;
        let text = serde_json::to_string_pretty(self).map_err(Error::Serialize)? + "\n";
        let temporary = file.with_extension("json.tmp");
        fs::write(&temporary, text)
            .map_err(Error::io(format!("writing {}", temporary.display())))?;
        fs::rename(&temporary, file).map_err(Error::io(format!("replacing {}", file.display())))
    }

    pub fn app(&self, id: &str) -> Result<&InstalledApp> {
        self.apps
            .iter()
            .find(|app| app.id == id)
            .ok_or_else(|| Error::UnknownApp(id.to_owned()))
    }

    pub fn contains(&self, id: &str) -> bool {
        self.apps.iter().any(|app| app.id == id)
    }

    /// Replaces the app with the same id, or adds it.
    pub fn put(&mut self, app: InstalledApp) {
        match self.apps.iter_mut().find(|existing| existing.id == app.id) {
            Some(existing) => *existing = app,
            None => {
                self.apps.push(app);
                self.apps.sort_by_key(|app| app.name.to_lowercase());
            }
        }
    }

    pub fn remove(&mut self, id: &str) -> Result<InstalledApp> {
        let position = self
            .apps
            .iter()
            .position(|app| app.id == id)
            .ok_or_else(|| Error::UnknownApp(id.to_owned()))?;
        Ok(self.apps.remove(position))
    }
}
