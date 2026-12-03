//! Every folder AIM reads or writes. Built once from the environment, or from a
//! fake home folder in tests, so nothing else looks at `HOME` or `XDG_*`.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};

const MANIFEST_FILE: &str = "manifest.json";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Paths {
    /// Where the AppImages themselves live.
    pub apps_dir: PathBuf,
    /// Where the rewritten `.desktop` files go.
    pub applications_dir: PathBuf,
    pub icons_dir: PathBuf,
    pub bin_dir: PathBuf,
    /// Searched for leftover configuration on uninstall.
    pub config_dir: PathBuf,
    /// AIM's own data: the manifest.
    pub data_dir: PathBuf,
}

impl Paths {
    /// The standard locations under `home`, with AIM's own data in `data_dir`.
    pub fn for_home(home: &Path, data_dir: PathBuf) -> Paths {
        let data_home = home.join(".local/share");
        Paths::with_xdg(home, &data_home, &home.join(".config"), data_dir)
    }

    /// Like [`Paths::for_home`], but honours `XDG_DATA_HOME` and `XDG_CONFIG_HOME`.
    pub fn from_environment(data_dir: PathBuf) -> Result<Paths> {
        let home = std::env::var_os("HOME")
            .filter(|home| !home.is_empty())
            .map(PathBuf::from)
            .ok_or(Error::NoHome)?;
        // The XDG spec says relative values are invalid and must be ignored.
        let xdg = |name: &str, fallback: PathBuf| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .unwrap_or(fallback)
        };
        let data_home = xdg("XDG_DATA_HOME", home.join(".local/share"));
        let config_home = xdg("XDG_CONFIG_HOME", home.join(".config"));
        Ok(Paths::with_xdg(&home, &data_home, &config_home, data_dir))
    }

    fn with_xdg(home: &Path, data_home: &Path, config_home: &Path, data_dir: PathBuf) -> Paths {
        Paths {
            apps_dir: home.join("Applications"),
            applications_dir: data_home.join("applications"),
            icons_dir: data_home.join("icons/hicolor"),
            bin_dir: home.join(".local/bin"),
            config_dir: config_home.to_path_buf(),
            data_dir,
        }
    }

    pub fn manifest_file(&self) -> PathBuf {
        self.data_dir.join(MANIFEST_FILE)
    }
}
