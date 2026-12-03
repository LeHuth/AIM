import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { isTauri } from "./api";

/** Native file picker in Tauri; in a browser the dev server can only read paths typed in. */
export async function pickAppImage(): Promise<string | null> {
  if (!isTauri) {
    const typed = window.prompt("Path to an AppImage, as seen by the dev server:");
    return typed?.trim() || null;
  }
  // Many AppImages are published without the extension, so "All files" stays available.
  const picked = await open({
    multiple: false,
    directory: false,
    filters: [
      { name: "AppImages", extensions: ["AppImage", "appimage"] },
      { name: "All files", extensions: ["*"] },
    ],
  });
  return typeof picked === "string" ? picked : null;
}

/** Calls `onDrop` with the first file dropped onto the window (Tauri only). */
export async function listenForDroppedFiles(onDrop: (path: string) => void, onHover: (hovering: boolean) => void) {
  if (!isTauri) return;
  await getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type === "over" || event.payload.type === "enter") onHover(true);
    else if (event.payload.type === "leave") onHover(false);
    else if (event.payload.type === "drop") {
      onHover(false);
      const [first] = event.payload.paths;
      if (first) onDrop(first);
    }
  });
}
