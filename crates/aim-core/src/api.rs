//! The one command surface of the app. The Tauri shell and the dev server both
//! forward `(command, JSON args)` here, so the UI talks to the same code either way.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use base64::Engine;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::appimage;
use crate::desktop::DesktopEntry;
use crate::error::{Error, Result};
use crate::integration::{self, InstallRequest, Outcome};
use crate::manifest::{InstalledApp, LaunchOptions, Manifest};
use crate::paths::Paths;
use crate::system::SystemStatus;
use crate::update::{self, UpdateSource};

/// All state is on disk. `manifest_lock` serializes the read-modify-write cycles on the
/// manifest; reads need no lock because the manifest is replaced by an atomic rename.
pub struct Session {
    paths: Paths,
    manifest_lock: Mutex<()>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Status<'a> {
    paths: &'a Paths,
    system: SystemStatus,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppView {
    #[serde(flatten)]
    app: InstalledApp,
    icon_data_url: Option<String>,
}

/// What the install dialog shows before anything is written.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Candidate {
    path: PathBuf,
    name: String,
    comment: Option<String>,
    icon_data_url: Option<String>,
    update_info: Option<String>,
    suggested_source: Option<UpdateSource>,
    suggested_launch: LaunchOptions,
    needs_libfuse2: bool,
    can_mount: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum UpdateStatus {
    UpToDate,
    Available,
    /// A URL without ETag or Last-Modified; only downloading can tell.
    Unknown,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateCheck {
    status: UpdateStatus,
    latest_version: Option<String>,
    file_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateOutcome {
    app: AppView,
    /// False when the download was identical to the installed file.
    updated: bool,
    warnings: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChangeOutcome {
    app: AppView,
    warnings: Vec<String>,
}

#[derive(Deserialize)]
struct PathArgs {
    path: PathBuf,
}

#[derive(Deserialize)]
struct IdArgs {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallArgs {
    path: PathBuf,
    link_to_bin: bool,
    launch: LaunchOptions,
    update_source: Option<UpdateSource>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UninstallArgs {
    id: String,
    #[serde(default)]
    config_folders: Vec<PathBuf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LaunchArgs {
    id: String,
    launch: LaunchOptions,
    link_to_bin: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceArgs {
    id: String,
    update_source: Option<UpdateSource>,
}

impl Session {
    pub fn open(paths: Paths) -> Session {
        Session {
            paths,
            manifest_lock: Mutex::new(()),
        }
    }

    pub fn handle(&self, command: &str, args: Value) -> Result<Value> {
        match command {
            "status" => to_json(Status {
                paths: &self.paths,
                system: SystemStatus::detect(&self.paths.bin_dir),
            }),
            "listApps" => to_json(
                self.manifest()?
                    .apps
                    .into_iter()
                    .map(app_view)
                    .collect::<Vec<_>>(),
            ),
            "inspect" => {
                let args: PathArgs = parse(command, args)?;
                to_json(self.inspect(&args.path)?)
            }
            "install" => {
                let args: InstallArgs = parse(command, args)?;
                let request = InstallRequest {
                    source: args.path,
                    link_to_bin: args.link_to_bin,
                    launch: args.launch,
                    update_source: args.update_source,
                };
                let _guard = self.lock();
                let mut manifest = self.manifest()?;
                let outcome = integration::install(&self.paths, &mut manifest, &request)?;
                to_json(change_outcome(outcome))
            }
            "configFolders" => {
                let args: IdArgs = parse(command, args)?;
                let manifest = self.manifest()?;
                to_json(integration::config_folders(
                    &self.paths,
                    manifest.app(&args.id)?,
                ))
            }
            "uninstall" => {
                let args: UninstallArgs = parse(command, args)?;
                let _guard = self.lock();
                let mut manifest = self.manifest()?;
                to_json(integration::uninstall(
                    &self.paths,
                    &mut manifest,
                    &args.id,
                    &args.config_folders,
                )?)
            }
            "setLaunchOptions" => {
                let args: LaunchArgs = parse(command, args)?;
                let _guard = self.lock();
                let mut manifest = self.manifest()?;
                let outcome = integration::reintegrate(
                    &self.paths,
                    manifest.app(&args.id)?,
                    args.launch,
                    args.link_to_bin,
                )?;
                manifest.put(outcome.app.clone());
                manifest.save(&self.paths.manifest_file())?;
                to_json(change_outcome(outcome))
            }
            "setUpdateSource" => {
                let args: SourceArgs = parse(command, args)?;
                if let Some(source) = &args.update_source {
                    source.validate()?;
                }
                let _guard = self.lock();
                let mut manifest = self.manifest()?;
                let app = InstalledApp {
                    // A new source has its own releases; the old marker means nothing there.
                    remote_marker: None,
                    update_source: args.update_source,
                    ..manifest.app(&args.id)?.clone()
                };
                manifest.put(app.clone());
                manifest.save(&self.paths.manifest_file())?;
                to_json(app_view(app))
            }
            "checkUpdate" => {
                let args: IdArgs = parse(command, args)?;
                to_json(self.check_update(&args.id)?)
            }
            "update" => {
                let args: IdArgs = parse(command, args)?;
                to_json(self.update(&args.id)?)
            }
            unknown => Err(Error::UnknownCommand(unknown.to_owned())),
        }
    }

    fn manifest(&self) -> Result<Manifest> {
        Manifest::load(&self.paths.manifest_file())
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        // The guarded data is on disk; a panic elsewhere leaves nothing inconsistent here.
        self.manifest_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Extracts from a temporary executable copy, so the user's file stays untouched
    /// until the install itself.
    fn inspect(&self, path: &Path) -> Result<Candidate> {
        let inspection = appimage::inspect(path)?;
        let work_dir = appimage::TemporaryDir::create()?;
        let copy = work_dir.path.join("candidate.AppImage");
        fs::copy(path, &copy).map_err(Error::io(format!("copying {}", path.display())))?;
        fs::set_permissions(&copy, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .map_err(Error::io(format!("making {} executable", copy.display())))?;
        let extracted = appimage::extract(&copy)?;
        let entry = DesktopEntry::parse(&extracted.desktop_text)?;
        let system = SystemStatus::detect(&self.paths.bin_dir);
        Ok(Candidate {
            path: path.to_path_buf(),
            name: entry.name,
            comment: entry.comment,
            icon_data_url: extracted
                .icon
                .as_ref()
                .map(|icon| data_url(icon.extension(), &icon.bytes)),
            suggested_source: inspection
                .update_info
                .as_deref()
                .and_then(UpdateSource::from_update_info),
            suggested_launch: system.default_launch_options(&inspection),
            can_mount: system.can_mount(&inspection),
            needs_libfuse2: inspection.needs_libfuse2,
            update_info: inspection.update_info,
        })
    }

    fn check_update(&self, id: &str) -> Result<UpdateCheck> {
        let app = self.manifest()?.app(id)?.clone();
        let source = app
            .update_source
            .as_ref()
            .ok_or_else(|| Error::NoUpdateSource(app.name.clone()))?;
        let release = update::latest_release(source)?;
        let status = match (&release.marker, &app.remote_marker) {
            (None, _) => UpdateStatus::Unknown,
            (Some(latest), Some(installed)) if latest == installed => UpdateStatus::UpToDate,
            // Installed before AIM knew the source: a published checksum can still prove it current.
            (Some(_), _) if release.sha256.as_ref() == Some(&app.sha256) => {
                self.record_release(id, &release)?;
                UpdateStatus::UpToDate
            }
            (Some(_), _) => UpdateStatus::Available,
        };
        Ok(UpdateCheck {
            status,
            latest_version: release.version,
            file_name: release.file_name,
        })
    }

    /// Downloads without the manifest lock, which only guards the final bookkeeping.
    fn update(&self, id: &str) -> Result<UpdateOutcome> {
        let app = self.manifest()?.app(id)?.clone();
        let source = app
            .update_source
            .as_ref()
            .ok_or_else(|| Error::NoUpdateSource(app.name.clone()))?;
        let release = update::latest_release(source)?;
        let staged = integration::download_update(&self.paths, &release)?;
        if staged.sha256 == app.sha256 {
            let app = self.record_release(id, &release)?;
            return Ok(UpdateOutcome {
                app: app_view(app),
                updated: false,
                warnings: Vec::new(),
            });
        }
        let _guard = self.lock();
        let mut manifest = self.manifest()?;
        // Read again under the lock: launch options may have changed during the download.
        let current = manifest.app(id)?.clone();
        let outcome = integration::apply_update(&self.paths, &current, staged, &release)?;
        manifest.put(outcome.app.clone());
        manifest.save(&self.paths.manifest_file())?;
        Ok(UpdateOutcome {
            app: app_view(outcome.app),
            updated: true,
            warnings: outcome.warnings,
        })
    }

    /// Remembers that the installed file is `release`, without touching the file.
    fn record_release(&self, id: &str, release: &update::Release) -> Result<InstalledApp> {
        let _guard = self.lock();
        let mut manifest = self.manifest()?;
        let current = manifest.app(id)?;
        let app = InstalledApp {
            remote_marker: release.marker.clone(),
            version: release.version.clone().or_else(|| current.version.clone()),
            ..current.clone()
        };
        manifest.put(app.clone());
        manifest.save(&self.paths.manifest_file())?;
        Ok(app)
    }
}

fn change_outcome(outcome: Outcome) -> ChangeOutcome {
    ChangeOutcome {
        app: app_view(outcome.app),
        warnings: outcome.warnings,
    }
}

/// The webview cannot load files from the home folder, so icons travel as data URLs.
fn app_view(app: InstalledApp) -> AppView {
    let icon_data_url = app.icon.as_ref().and_then(|icon| {
        let extension = icon.extension()?.to_str()?;
        Some(data_url(extension, &fs::read(icon).ok()?))
    });
    AppView { app, icon_data_url }
}

fn data_url(extension: &str, bytes: &[u8]) -> String {
    let mime = if extension == "svg" {
        "image/svg+xml"
    } else {
        "image/png"
    };
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

fn parse<T: DeserializeOwned>(command: &str, args: Value) -> Result<T> {
    let args = if args.is_null() {
        Value::Object(Default::default())
    } else {
        args
    };
    serde_json::from_value(args).map_err(|source| Error::InvalidArguments {
        command: command.to_owned(),
        source,
    })
}

fn to_json<T: serde::Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(Error::Serialize)
}
