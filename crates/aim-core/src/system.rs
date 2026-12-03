//! Facts about the host that decide how AppImages must be launched.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use crate::appimage::Inspection;
use crate::manifest::LaunchOptions;

const LIBFUSE2_NAME: &str = "libfuse.so.2";
/// 1 on Ubuntu 24.04+: unprivileged user namespaces need an AppArmor profile, which
/// breaks the Chromium sandbox of Electron apps.
const USERNS_RESTRICTION: &str = "/proc/sys/kernel/apparmor_restrict_unprivileged_userns";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    pub fuse_device: bool,
    pub fusermount: bool,
    pub libfuse2: bool,
    pub user_namespaces_restricted: bool,
    pub update_desktop_database: bool,
    /// Whether `bin_dir` is on `PATH`; links there are useless otherwise.
    pub bin_dir_on_path: bool,
}

impl SystemStatus {
    pub fn detect(bin_dir: &Path) -> SystemStatus {
        SystemStatus {
            fuse_device: Path::new("/dev/fuse").exists(),
            fusermount: find_program("fusermount").is_some()
                || find_program("fusermount3").is_some(),
            libfuse2: has_libfuse2(),
            user_namespaces_restricted: std::fs::read_to_string(USERNS_RESTRICTION)
                .is_ok_and(|value| value.trim() == "1"),
            update_desktop_database: find_program("update-desktop-database").is_some(),
            bin_dir_on_path: path_entries().any(|entry| entry == bin_dir),
        }
    }

    /// Whether the AppImage can mount itself. Static runtimes need only FUSE itself;
    /// old ones also need libfuse2, which newer distros no longer install.
    pub fn can_mount(&self, inspection: &Inspection) -> bool {
        self.fuse_device && self.fusermount && (self.libfuse2 || !inspection.needs_libfuse2)
    }

    /// Extract-and-run where FUSE cannot work. `--no-sandbox` is never a default: it is
    /// only right for Electron apps, which AIM cannot tell apart reliably.
    pub fn default_launch_options(&self, inspection: &Inspection) -> LaunchOptions {
        LaunchOptions {
            no_sandbox: false,
            extract_and_run: !self.can_mount(inspection),
        }
    }
}

pub fn find_program(name: &str) -> Option<PathBuf> {
    path_entries()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

fn path_entries() -> impl Iterator<Item = PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).collect::<Vec<_>>().into_iter()
}

/// Asks the dynamic linker cache; systems without one (NixOS) count as lacking libfuse2,
/// which only makes AIM pick the slower but always working extract-and-run.
fn has_libfuse2() -> bool {
    let ldconfig = find_program("ldconfig").unwrap_or_else(|| PathBuf::from("/sbin/ldconfig"));
    Command::new(ldconfig)
        .arg("-p")
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(LIBFUSE2_NAME))
}

/// Refreshes the MIME cache of the applications folder. Desktop environments also watch
/// the folder, so a failure only delays the menu entry and is reported as a warning.
pub fn update_desktop_database(applications_dir: &Path) -> Option<String> {
    find_program("update-desktop-database")?;
    match Command::new("update-desktop-database")
        .arg(applications_dir)
        .output()
    {
        Ok(output) if output.status.success() => None,
        Ok(output) => Some(format!(
            "update-desktop-database failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(error) => Some(format!("update-desktop-database failed: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(libfuse2: bool) -> SystemStatus {
        SystemStatus {
            fuse_device: true,
            fusermount: true,
            libfuse2,
            user_namespaces_restricted: false,
            update_desktop_database: true,
            bin_dir_on_path: true,
        }
    }

    #[test]
    fn only_old_runtimes_need_libfuse2() {
        let old = Inspection {
            update_info: None,
            needs_libfuse2: true,
        };
        let new = Inspection {
            update_info: None,
            needs_libfuse2: false,
        };
        assert!(status(false).default_launch_options(&old).extract_and_run);
        assert!(!status(false).default_launch_options(&new).extract_and_run);
        assert!(!status(true).default_launch_options(&old).extract_and_run);
    }
}
