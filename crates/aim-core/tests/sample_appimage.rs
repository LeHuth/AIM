//! Installs and uninstalls a real AppImage in a temporary home folder. AppImages are
//! large and not part of the repository, so this is skipped unless `AIM_SAMPLE_APPIMAGE`
//! names one; the file is copied first, because installing moves it.

use std::fs;
use std::path::PathBuf;

use aim_core::{Paths, Session};
use serde_json::{Value, json};

fn sample() -> Option<PathBuf> {
    let Some(path) = std::env::var_os("AIM_SAMPLE_APPIMAGE") else {
        eprintln!("AIM_SAMPLE_APPIMAGE is not set; skipping");
        return None;
    };
    Some(PathBuf::from(path))
}

fn path_of(value: &Value) -> PathBuf {
    PathBuf::from(value.as_str().expect("a path string"))
}

#[test]
fn installs_and_uninstalls_a_real_appimage() {
    let Some(sample) = sample() else { return };
    let home = std::env::temp_dir().join(format!("aim-sample-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(home.join("Downloads")).unwrap();
    let source = home.join("Downloads/sample.AppImage");
    fs::copy(&sample, &source).unwrap();
    let session = Session::open(Paths::for_home(&home, home.join("data")));

    let candidate = session
        .handle("inspect", json!({ "path": source }))
        .unwrap();
    assert!(!candidate["name"].as_str().unwrap().is_empty());

    let outcome = session
        .handle(
            "install",
            json!({
                "path": source,
                "linkToBin": true,
                "launch": { "noSandbox": true, "extractAndRun": false },
                "updateSource": null,
            }),
        )
        .unwrap();
    let app = &outcome["app"];
    let id = app["id"].as_str().unwrap().to_owned();
    let appimage = path_of(&app["appimage"]);
    let desktop_file = path_of(&app["desktopFile"]);
    let bin_link = path_of(&app["binLink"]);
    assert!(!source.exists(), "the source is moved");
    assert!(appimage.starts_with(home.join("Applications")));
    assert_eq!(fs::read_link(&bin_link).unwrap(), appimage);
    let desktop_text = fs::read_to_string(&desktop_file).unwrap();
    assert!(desktop_text.contains(&format!("Exec=\"{}\" --no-sandbox", appimage.display())));

    let reinstall = session.handle("install", json!({
        "path": appimage, "linkToBin": false, "launch": { "noSandbox": false, "extractAndRun": false }, "updateSource": null,
    }));
    assert!(reinstall.is_err(), "the same app cannot be installed twice");
    assert!(
        appimage.exists(),
        "a refused install leaves the installed file alone"
    );

    let changed = session
        .handle(
            "setLaunchOptions",
            json!({ "id": id, "launch": { "noSandbox": false, "extractAndRun": true }, "linkToBin": false }),
        )
        .unwrap();
    assert!(changed["app"]["binLink"].is_null());
    assert!(!bin_link.exists());
    let desktop_text = fs::read_to_string(&desktop_file).unwrap();
    assert!(desktop_text.contains(&format!(
        "Exec=\"{}\" --appimage-extract-and-run",
        appimage.display()
    )));

    let listed = session.handle("listApps", Value::Null).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1);

    session.handle("uninstall", json!({ "id": id })).unwrap();
    let leftovers: Vec<_> = [&appimage, &desktop_file]
        .into_iter()
        .filter(|path| path.exists())
        .collect();
    let listed = session.handle("listApps", Value::Null).unwrap();
    fs::remove_dir_all(&home).unwrap();
    assert!(leftovers.is_empty(), "left behind: {leftovers:?}");
    assert!(listed.as_array().unwrap().is_empty());
}
