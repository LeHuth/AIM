# AIM

AIM is a desktop app that installs, updates, and uninstalls AppImages. An
AppImage is a single executable, so AIM mostly keeps track of the files that
integrate it into the desktop: the menu entry, the icon, and an optional link in
`~/.local/bin`.

The app is built with Tauri 2 and Vue 3, like boxoffice-viewer and mail-viewer.
Rust does all the work, and Vue only renders what Rust returns.

## Features

- **Install**: moves the AppImage to `~/Applications/<id>.AppImage`, makes it
  executable, extracts its `.desktop` file and icon with `--appimage-extract`,
  rewrites `Exec=` and `Icon=`, and runs `update-desktop-database`.
- **Uninstall**: deletes every file that the manifest lists for the app. AIM
  also suggests `~/.config` folders named like the app, and deletes only the
  ones that you tick.
- **Update**: checks the latest GitHub release (matched by an asset pattern) or
  a plain HTTPS URL (by ETag or Last-Modified). It downloads next to the
  installed file, verifies the SHA-256 checksum when GitHub publishes one, and
  replaces the file with one atomic rename.
- **Embedded update info**: a `gh-releases-zsync|…` entry in the `.upd_info`
  ELF section fills in the GitHub source when you install.
- **Launch options**: `--appimage-extract-and-run` when FUSE can't work, for
  example when an older runtime needs a libfuse2 that the system lacks.
  `--no-sandbox` for Electron apps on systems where AppArmor restricts user
  namespaces.

## Project layout

| Path | Contents |
| --- | --- |
| `crates/aim-core` | AppImage inspection, desktop integration, the manifest, updates, and the command dispatcher `Session::handle`. |
| `crates/dev-server` | A small HTTP server that exposes the same commands, so the UI also runs in a browser. |
| `src-tauri` | The Tauri shell. One `call` command forwards to `Session::handle`. |
| `src` | The Vue frontend. `src/api.ts` sends every command through Tauri IPC or the dev server. |

## Prerequisites

To build the app, you need the following:

- Rust (stable).
- Node.js 22 or later.
- The Tauri 2 system dependencies for your platform. For more information, see
  [Tauri prerequisites](https://tauri.app/start/prerequisites/).

## Run the desktop app

1. Install the frontend dependencies:

   ```
   npm install
   ```

1. Start the app in development mode:

   ```
   npm run tauri dev
   ```

1. To install an AppImage, in the sidebar, click **+** next to **Apps**. You can
   also drop an AppImage onto the window.

To build an installer, run `npm run tauri build`.

## Run the UI in a browser

1. Start the dev server:

   ```
   npm run dev-server -- --home HOME_FOLDER
   ```

   Replace `HOME_FOLDER` with a scratch folder that stands in for your home
   folder. Without `--home`, the dev server installs into your real home folder.

1. In a second terminal, start Vite:

   ```
   npm run dev
   ```

1. Open `http://localhost:1440`.

In browser mode, **Install AppImage…** asks for a path that the dev server can
read.

## Test

```
cargo test -p aim-core
```

One integration test installs and uninstalls a real AppImage in a temporary
home folder. It's skipped unless you set `AIM_SAMPLE_APPIMAGE`:

```
AIM_SAMPLE_APPIMAGE=PATH_TO_APPIMAGE cargo test -p aim-core
```

To check the frontend types, run `npx vue-tsc --noEmit`.

## Storage

AIM records each installed app in `manifest.json` in its app data folder
(`~/.local/share/dev.aim.manager/`). Each entry lists the files that AIM created,
the launch options, the update source, and the SHA-256 checksum of the installed
file. The version is the release tag of the last update, because AppImages carry
no reliable version of their own.

## Security notes

- Installing runs the AppImage's runtime with `--appimage-extract` to read its
  `.desktop` file and icon. Only install AppImages that you trust.
- Update URLs must use HTTPS. GitHub's published asset checksums are verified
  when they exist. AIM doesn't verify embedded GPG signatures.
- Uninstall deletes only `~/.config` folders that AIM itself offered.
