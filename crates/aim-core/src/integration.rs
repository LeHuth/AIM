//! The files AIM creates around an AppImage (the file itself, the `.desktop` file, the
//! icon, the `~/.local/bin` link) and their removal.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::appimage::{self, Extracted};
use crate::desktop::{self, DesktopEntry};
use crate::error::{Error, Result};
use crate::manifest::{InstalledApp, LaunchOptions, Manifest};
use crate::paths::Paths;
use crate::system;
use crate::update::{self, Release, UpdateSource};

const EXTRACT_AND_RUN_FLAG: &str = "--appimage-extract-and-run";
const NO_SANDBOX_FLAG: &str = "--no-sandbox";

pub struct InstallRequest {
    pub source: PathBuf,
    pub link_to_bin: bool,
    pub launch: LaunchOptions,
    pub update_source: Option<UpdateSource>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub app: InstalledApp,
    /// Steps that failed without making the result unusable, such as a stale menu cache.
    pub warnings: Vec<String>,
}

/// Copies the AppImage into the apps folder, integrates it, records it in `manifest`,
/// and only then deletes the source. A failure on the way removes what was created.
pub fn install(
    paths: &Paths,
    manifest: &mut Manifest,
    request: &InstallRequest,
) -> Result<Outcome> {
    if let Some(source) = &request.update_source {
        source.validate()?;
    }
    let inspection = appimage::inspect(&request.source)?;
    let mut rollback = Rollback::default();
    let staged = stage_copy(paths, &request.source, &mut rollback)?;
    let extracted = appimage::extract(&staged)?;
    let entry = DesktopEntry::parse(&extracted.desktop_text)?;
    let id = app_id(&extracted.desktop_stem, &entry.name);
    if manifest.contains(&id) {
        return Err(Error::AlreadyInstalled(entry.name));
    }

    let target = paths.apps_dir.join(format!("{id}.AppImage"));
    let source_is_target = same_file(&request.source, &target);
    let bin_link = request
        .link_to_bin
        .then(|| paths.bin_dir.join(id.to_lowercase()));
    let desktop_file = desktop_file_path(paths, &id);
    let mut new_paths = vec![&desktop_file];
    new_paths.extend(bin_link.as_ref());
    if !source_is_target {
        new_paths.push(&target);
    }
    if let Some(taken) = new_paths.into_iter().find(|path| exists(path)) {
        return Err(Error::PathTaken(taken.clone()));
    }

    rename(&staged, &target)?;
    rollback.forget(&staged);
    // Rolling back must never delete the user's own file.
    if !source_is_target {
        rollback.add(target.clone());
    }
    let (desktop_file, icon) =
        write_desktop_integration(paths, &id, &target, &extracted, request.launch, None)?;
    rollback.add(desktop_file.clone());
    rollback.extend(icon.clone());
    if let Some(link) = &bin_link {
        create_bin_link(&target, link)?;
        rollback.add(link.clone());
    }

    let app = InstalledApp {
        id,
        name: entry.name,
        comment: entry.comment,
        startup_wm_class: entry.startup_wm_class,
        version: None,
        sha256: update::sha256_of_file(&target)?,
        appimage: target,
        desktop_file,
        icon,
        bin_link,
        launch: request.launch,
        update_source: request.update_source.clone(),
        embedded_update_info: inspection.update_info,
        remote_marker: None,
        installed_at: now(),
        updated_at: None,
    };
    manifest.put(app.clone());
    manifest.save(&paths.manifest_file())?;
    rollback.commit();

    let mut warnings: Vec<String> = system::update_desktop_database(&paths.applications_dir)
        .into_iter()
        .collect();
    if !source_is_target && let Err(error) = fs::remove_file(&request.source) {
        warnings.push(format!(
            "installed a copy, but could not delete {}: {error}",
            request.source.display()
        ));
    }
    Ok(Outcome { app, warnings })
}

/// Deletes every file the manifest lists for the app, plus the chosen `config_folders`,
/// which must be among [`config_folders`]. Files that are already gone are fine.
pub fn uninstall(
    paths: &Paths,
    manifest: &mut Manifest,
    id: &str,
    chosen_folders: &[PathBuf],
) -> Result<Vec<String>> {
    let app = manifest.app(id)?.clone();
    let allowed = config_folders(paths, &app);
    if let Some(folder) = chosen_folders
        .iter()
        .find(|folder| !allowed.contains(folder))
    {
        return Err(Error::NotAConfigFolder(folder.clone()));
    }
    let mut warnings = Vec::new();
    if let Some(link) = &app.bin_link {
        remove_own_link(link, &app.appimage, &mut warnings)?;
    }
    for file in [
        Some(&app.desktop_file),
        app.icon.as_ref(),
        Some(&app.appimage),
    ]
    .into_iter()
    .flatten()
    {
        remove_file_if_present(file)?;
    }
    for folder in chosen_folders {
        fs::remove_dir_all(folder).map_err(Error::io(format!("deleting {}", folder.display())))?;
    }
    manifest.remove(id)?;
    manifest.save(&paths.manifest_file())?;
    warnings.extend(system::update_desktop_database(&paths.applications_dir));
    Ok(warnings)
}

/// Folders in `~/.config` named like the app, its id, or its window class. Only a guess:
/// nothing ties an AppImage to its configuration.
pub fn config_folders(paths: &Paths, app: &InstalledApp) -> Vec<PathBuf> {
    let mut keys = vec![normalize(&app.id), normalize(&app.name)];
    // Reverse-DNS ids (org.kde.krita) name their folder after the last part.
    keys.extend(app.id.rsplit('.').next().map(normalize));
    keys.extend(app.startup_wm_class.as_deref().map(normalize));
    keys.retain(|key| !key.is_empty());
    let Ok(entries) = fs::read_dir(&paths.config_dir) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| keys.contains(&normalize(&entry.file_name().to_string_lossy())))
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    folders
}

/// Rewrites the `.desktop` file for new launch options and adds or removes the bin link.
pub fn reintegrate(
    paths: &Paths,
    app: &InstalledApp,
    launch: LaunchOptions,
    link_to_bin: bool,
) -> Result<Outcome> {
    let extracted = appimage::extract(&app.appimage)?;
    let (desktop_file, icon) = write_desktop_integration(
        paths,
        &app.id,
        &app.appimage,
        &extracted,
        launch,
        app.icon.as_deref(),
    )?;
    let mut warnings = Vec::new();
    let bin_link = match (&app.bin_link, link_to_bin) {
        (Some(link), true) => Some(link.clone()),
        (Some(link), false) => {
            remove_own_link(link, &app.appimage, &mut warnings)?;
            None
        }
        (None, true) => {
            let link = paths.bin_dir.join(app.id.to_lowercase());
            if exists(&link) {
                return Err(Error::PathTaken(link));
            }
            create_bin_link(&app.appimage, &link)?;
            Some(link)
        }
        (None, false) => None,
    };
    warnings.extend(system::update_desktop_database(&paths.applications_dir));
    let app = InstalledApp {
        desktop_file,
        icon,
        bin_link,
        launch,
        ..app.clone()
    };
    Ok(Outcome { app, warnings })
}

/// A download staged next to the installed file, ready for [`apply_update`].
pub struct StagedDownload {
    pub path: PathBuf,
    pub sha256: String,
}

impl Drop for StagedDownload {
    fn drop(&mut self) {
        update::discard(&self.path);
    }
}

pub fn download_update(paths: &Paths, release: &Release) -> Result<StagedDownload> {
    fs::create_dir_all(&paths.apps_dir)
        .map_err(Error::io(format!("creating {}", paths.apps_dir.display())))?;
    let path = staging_path(paths);
    // Removed on drop from here on, whether the download fails or the update does.
    let mut staged = StagedDownload {
        path,
        sha256: String::new(),
    };
    staged.sha256 = update::download(&release.download_url, &staged.path)?;
    if let Some(expected) = &release.sha256
        && *expected != staged.sha256
    {
        return Err(Error::ChecksumMismatch {
            name: release.file_name.clone(),
            expected: expected.clone(),
            actual: staged.sha256.clone(),
        });
    }
    appimage::check_type(&staged.path)?;
    make_executable(&staged.path)?;
    Ok(staged)
}

/// Replaces the installed file with the download in one rename, so a running instance
/// keeps its old file, and refreshes the `.desktop` file and icon from the new version.
pub fn apply_update(
    paths: &Paths,
    app: &InstalledApp,
    staged: StagedDownload,
    release: &Release,
) -> Result<Outcome> {
    let inspection = appimage::inspect(&staged.path)?;
    let extracted = appimage::extract(&staged.path)?;
    let entry = DesktopEntry::parse(&extracted.desktop_text)?;
    rename(&staged.path, &app.appimage)?;
    let (desktop_file, icon) = write_desktop_integration(
        paths,
        &app.id,
        &app.appimage,
        &extracted,
        app.launch,
        app.icon.as_deref(),
    )?;
    let warnings = system::update_desktop_database(&paths.applications_dir)
        .into_iter()
        .collect();
    let app = InstalledApp {
        name: entry.name,
        comment: entry.comment,
        startup_wm_class: entry.startup_wm_class,
        version: release.version.clone().or_else(|| app.version.clone()),
        desktop_file,
        icon,
        embedded_update_info: inspection.update_info,
        remote_marker: release.marker.clone(),
        sha256: staged.sha256.clone(),
        updated_at: Some(now()),
        ..app.clone()
    };
    Ok(Outcome { app, warnings })
}

/// Writes `<id>.desktop` and the icon, replacing AIM's earlier versions of both.
/// The `.desktop` file keeps the AppImage's own name so docks match it to the window.
fn write_desktop_integration(
    paths: &Paths,
    id: &str,
    appimage: &Path,
    extracted: &Extracted,
    launch: LaunchOptions,
    previous_icon: Option<&Path>,
) -> Result<(PathBuf, Option<PathBuf>)> {
    let icon = match &extracted.icon {
        Some(icon) => {
            let file = paths
                .icons_dir
                .join(icon.size_folder())
                .join("apps")
                .join(format!("{id}.{}", icon.extension()));
            write_file(&file, &icon.bytes)?;
            Some(file)
        }
        None => None,
    };
    if let Some(previous) = previous_icon.filter(|previous| Some(*previous) != icon.as_deref()) {
        remove_file_if_present(previous)?;
    }
    let mut flags = Vec::new();
    // The runtime only reads its own flags in first position.
    if launch.extract_and_run {
        flags.push(EXTRACT_AND_RUN_FLAG);
    }
    if launch.no_sandbox {
        flags.push(NO_SANDBOX_FLAG);
    }
    // An absolute Icon= works for any icon size, without an icon theme cache refresh.
    let text = desktop::rewrite(&extracted.desktop_text, appimage, &flags, icon.as_deref());
    let desktop_file = desktop_file_path(paths, id);
    write_file(&desktop_file, text.as_bytes())?;
    Ok((desktop_file, icon))
}

fn desktop_file_path(paths: &Paths, id: &str) -> PathBuf {
    paths.applications_dir.join(format!("{id}.desktop"))
}

/// The `.desktop` file name, limited to characters that are safe in file names and
/// `.desktop` ids; the app name if nothing is left.
fn app_id(desktop_stem: &str, name: &str) -> String {
    let clean = |text: &str| {
        let replaced: String = text
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || "._-".contains(character) {
                    character
                } else {
                    '-'
                }
            })
            .collect();
        replaced
            .trim_matches(|character| ".-".contains(character))
            .to_owned()
    };
    let id = clean(desktop_stem);
    if id.is_empty() { clean(name) } else { id }
}

fn normalize(name: &str) -> String {
    name.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn stage_copy(paths: &Paths, source: &Path, rollback: &mut Rollback) -> Result<PathBuf> {
    fs::create_dir_all(&paths.apps_dir)
        .map_err(Error::io(format!("creating {}", paths.apps_dir.display())))?;
    let staged = staging_path(paths);
    rollback.add(staged.clone());
    fs::copy(source, &staged).map_err(Error::io(format!(
        "copying {} to {}",
        source.display(),
        staged.display()
    )))?;
    make_executable(&staged)?;
    Ok(staged)
}

/// A hidden file in the apps folder: the same file system as the target, so renaming is atomic.
fn staging_path(paths: &Paths) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    paths.apps_dir.join(format!(
        ".aim-staging-{}-{}.AppImage",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

fn make_executable(path: &Path) -> Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .map_err(Error::io(format!("making {} executable", path.display())))
}

fn create_bin_link(target: &Path, link: &Path) -> Result<()> {
    if let Some(dir) = link.parent() {
        fs::create_dir_all(dir).map_err(Error::io(format!("creating {}", dir.display())))?;
    }
    std::os::unix::fs::symlink(target, link)
        .map_err(Error::io(format!("linking {}", link.display())))
}

/// Deletes the link only while it still points at the app; anything else there is the user's.
fn remove_own_link(link: &Path, appimage: &Path, warnings: &mut Vec<String>) -> Result<()> {
    match fs::read_link(link) {
        Ok(target) if target == appimage => remove_file_if_present(link),
        Ok(_) => {
            warnings.push(format!(
                "left {} alone: it no longer links to the app",
                link.display()
            ));
            Ok(())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => {
            warnings.push(format!(
                "left {} alone: it is no longer a link",
                link.display()
            ));
            Ok(())
        }
    }
}

fn write_file(file: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(Error::io(format!("creating {}", dir.display())))?;
    }
    fs::write(file, bytes).map_err(Error::io(format!("writing {}", file.display())))
}

fn rename(from: &Path, to: &Path) -> Result<()> {
    fs::rename(from, to).map_err(Error::io(format!(
        "moving {} to {}",
        from.display(),
        to.display()
    )))
}

fn remove_file_if_present(file: &Path) -> Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(Error::Io {
            context: format!("deleting {}", file.display()),
            source: error,
        }),
        _ => Ok(()),
    }
}

/// Also true for dangling symlinks, which would still block creating a file there.
fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn same_file(first: &Path, second: &Path) -> bool {
    match (first.canonicalize(), second.canonicalize()) {
        (Ok(first), Ok(second)) => first == second,
        _ => false,
    }
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

/// Files created by an install that is not finished yet; dropped without
/// [`Rollback::commit`], it deletes them.
#[derive(Default)]
struct Rollback {
    files: Vec<PathBuf>,
    committed: bool,
}

impl Rollback {
    fn add(&mut self, file: PathBuf) {
        self.files.push(file);
    }

    fn extend(&mut self, files: impl IntoIterator<Item = PathBuf>) {
        self.files.extend(files);
    }

    fn forget(&mut self, file: &Path) {
        self.files.retain(|known| known != file);
    }

    fn commit(mut self) {
        self.committed = true;
    }
}

impl Drop for Rollback {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        for file in &self.files {
            // Best effort: the install error that caused the rollback is what gets reported.
            let _ = fs::remove_file(file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appimage::{Icon, IconFormat};

    fn test_paths(name: &str) -> (PathBuf, Paths) {
        let home = std::env::temp_dir().join(format!("aim-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let paths = Paths::for_home(&home, home.join("data"));
        (home, paths)
    }

    fn sample_app(paths: &Paths) -> InstalledApp {
        InstalledApp {
            id: "org.example.Notes".to_owned(),
            name: "Example Notes".to_owned(),
            comment: None,
            startup_wm_class: Some("notes-app".to_owned()),
            version: None,
            appimage: paths.apps_dir.join("org.example.Notes.AppImage"),
            desktop_file: paths.applications_dir.join("org.example.Notes.desktop"),
            icon: None,
            bin_link: Some(paths.bin_dir.join("org.example.notes")),
            launch: LaunchOptions::default(),
            update_source: None,
            embedded_update_info: None,
            remote_marker: None,
            sha256: String::new(),
            installed_at: 0,
            updated_at: None,
        }
    }

    #[test]
    fn ids_are_safe_file_names() {
        assert_eq!(app_id("org.kde.krita", "Krita"), "org.kde.krita");
        assert_eq!(app_id("My App", "x"), "My-App");
        assert_eq!(app_id("..", "Some Name!"), "Some-Name");
    }

    #[test]
    fn config_folders_match_name_id_and_window_class() {
        let (home, paths) = test_paths("config");
        for folder in ["examplenotes", "Notes", "notes-app", "unrelated"] {
            fs::create_dir_all(paths.config_dir.join(folder)).unwrap();
        }
        fs::write(paths.config_dir.join("notes"), "a file, not a folder").unwrap();
        let found = config_folders(&paths, &sample_app(&paths));
        fs::remove_dir_all(&home).unwrap();
        let names: Vec<_> = found
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["Notes", "examplenotes", "notes-app"]);
    }

    #[test]
    fn uninstall_deletes_the_listed_files_and_only_offered_folders() {
        let (home, paths) = test_paths("uninstall");
        let app = sample_app(&paths);
        write_file(&app.appimage, b"binary").unwrap();
        write_file(&app.desktop_file, b"[Desktop Entry]").unwrap();
        create_bin_link(&app.appimage, app.bin_link.as_ref().unwrap()).unwrap();
        let config = paths.config_dir.join("notes-app");
        fs::create_dir_all(&config).unwrap();
        let mut manifest = Manifest::default();
        manifest.put(app.clone());

        let outside = home.join("elsewhere");
        let refused = uninstall(
            &paths,
            &mut manifest,
            &app.id,
            std::slice::from_ref(&outside),
        );
        assert!(matches!(refused, Err(Error::NotAConfigFolder(_))));

        uninstall(
            &paths,
            &mut manifest,
            &app.id,
            std::slice::from_ref(&config),
        )
        .unwrap();
        let leftovers = [
            &app.appimage,
            &app.desktop_file,
            app.bin_link.as_ref().unwrap(),
            &config,
        ]
        .iter()
        .any(|path| exists(path));
        let saved = Manifest::load(&paths.manifest_file()).unwrap();
        fs::remove_dir_all(&home).unwrap();
        assert!(!leftovers);
        assert!(saved.apps.is_empty());
    }

    #[test]
    fn desktop_integration_writes_exec_flags_and_replaces_the_old_icon() {
        let (home, paths) = test_paths("integration");
        let old_icon = paths.icons_dir.join("scalable/apps/notes.svg");
        write_file(&old_icon, b"<svg/>").unwrap();
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&64u32.to_be_bytes());
        png.extend_from_slice(&64u32.to_be_bytes());
        let extracted = Extracted {
            desktop_stem: "notes".to_owned(),
            desktop_text: "[Desktop Entry]\nName=Notes\nExec=notes %U\nIcon=notes\n".to_owned(),
            icon: Some(Icon {
                format: IconFormat::Png,
                bytes: png,
            }),
        };
        let launch = LaunchOptions {
            no_sandbox: true,
            extract_and_run: true,
        };
        let appimage = paths.apps_dir.join("notes.AppImage");
        let (desktop_file, icon) = write_desktop_integration(
            &paths,
            "notes",
            &appimage,
            &extracted,
            launch,
            Some(&old_icon),
        )
        .unwrap();
        let text = fs::read_to_string(&desktop_file).unwrap();
        let old_icon_left = exists(&old_icon);
        fs::remove_dir_all(&home).unwrap();
        let icon = icon.unwrap();
        assert!(icon.ends_with("icons/hicolor/64x64/apps/notes.png"));
        assert!(text.contains(&format!(
            "Exec=\"{}\" --appimage-extract-and-run --no-sandbox %U",
            appimage.display()
        )));
        assert!(text.contains(&format!("Icon={}", icon.display())));
        assert!(!old_icon_left);
    }
}
