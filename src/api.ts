import { invoke } from "@tauri-apps/api/core";
import type {
  Candidate,
  ChangeOutcome,
  InstalledApp,
  LaunchOptions,
  Status,
  UpdateCheck,
  UpdateOutcome,
  UpdateSource,
} from "./types";

export const isTauri = "__TAURI_INTERNALS__" in window;

/** Every command runs in Rust (aim-core `Session::handle`), via Tauri IPC or the dev server. */
async function call<T>(command: string, args: object = {}): Promise<T> {
  if (isTauri) {
    return invoke<T>("call", { command, args });
  }
  const response = await fetch(`/api/${command}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(args),
  });
  const body = await response.json();
  if (!response.ok) {
    throw new Error(body.error ?? `${command} failed with ${response.status}`);
  }
  return body as T;
}

export const api = {
  status: () => call<Status>("status"),
  listApps: () => call<InstalledApp[]>("listApps"),
  inspect: (path: string) => call<Candidate>("inspect", { path }),
  install: (path: string, linkToBin: boolean, launch: LaunchOptions, updateSource: UpdateSource | null) =>
    call<ChangeOutcome>("install", { path, linkToBin, launch, updateSource }),
  configFolders: (id: string) => call<string[]>("configFolders", { id }),
  uninstall: (id: string, configFolders: string[]) => call<string[]>("uninstall", { id, configFolders }),
  setLaunchOptions: (id: string, launch: LaunchOptions, linkToBin: boolean) =>
    call<ChangeOutcome>("setLaunchOptions", { id, launch, linkToBin }),
  setUpdateSource: (id: string, updateSource: UpdateSource | null) =>
    call<InstalledApp>("setUpdateSource", { id, updateSource }),
  checkUpdate: (id: string) => call<UpdateCheck>("checkUpdate", { id }),
  update: (id: string) => call<UpdateOutcome>("update", { id }),
};
