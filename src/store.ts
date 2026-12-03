import { computed, reactive } from "vue";
import { api } from "./api";
import type { Candidate, InstalledApp, LaunchOptions, Status, UpdateCheck, UpdateSource } from "./types";

export type View = "app" | "updates" | "system";
export type CheckResult = UpdateCheck | { error: string };

/** Busy key while a file is inspected or installed; apps use their id. */
export const INSTALL_KEY = "install";

export const state = reactive({
  apps: [] as InstalledApp[],
  selectedAppId: null as string | null,
  view: "app" as View,
  status: null as Status | null,
  /** The AppImage shown in the install dialog. */
  candidate: null as Candidate | null,
  /** The app shown in the uninstall dialog. */
  uninstalling: null as InstalledApp | null,
  checks: {} as Record<string, CheckResult>,
  busy: [] as string[],
  notice: null as string | null,
});

export const selectedApp = computed(() => state.apps.find((app) => app.id === state.selectedAppId) ?? null);
export const availableUpdates = computed(() =>
  state.apps.filter((app) => {
    const check = state.checks[app.id];
    return check && "status" in check && check.status === "available";
  }),
);

export function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function isBusy(key: string): boolean {
  return state.busy.includes(key);
}

/** Marks `key` busy while `task` runs and turns a failure into the notice. */
async function whileBusy<T>(key: string, task: () => Promise<T>): Promise<T | undefined> {
  state.busy.push(key);
  try {
    return await task();
  } catch (error) {
    state.notice = errorMessage(error);
    return undefined;
  } finally {
    state.busy.splice(state.busy.indexOf(key), 1);
  }
}

function showWarnings(warnings: string[]) {
  state.notice = warnings.length ? warnings.join(" ") : null;
}

function replaceApp(app: InstalledApp) {
  const index = state.apps.findIndex((existing) => existing.id === app.id);
  if (index >= 0) state.apps[index] = app;
}

export function selectApp(id: string) {
  state.selectedAppId = id;
  state.view = "app";
}

export async function refreshApps() {
  state.apps = await api.listApps();
  if (!state.apps.some((app) => app.id === state.selectedAppId)) {
    state.selectedAppId = state.apps[0]?.id ?? null;
  }
}

export async function refreshStatus() {
  state.status = await api.status();
}

/** Reads the file's name, icon, and update info for the install dialog; nothing is written yet. */
export async function openInstallDialog(path: string) {
  const candidate = await whileBusy(INSTALL_KEY, () => api.inspect(path));
  if (candidate) state.candidate = candidate;
}

export async function install(linkToBin: boolean, launch: LaunchOptions, updateSource: UpdateSource | null) {
  const candidate = state.candidate;
  if (!candidate) return;
  const outcome = await whileBusy(INSTALL_KEY, () => api.install(candidate.path, linkToBin, launch, updateSource));
  if (!outcome) return;
  state.candidate = null;
  await refreshApps();
  selectApp(outcome.app.id);
  showWarnings(outcome.warnings);
}

export async function uninstall(id: string, configFolders: string[]) {
  const warnings = await whileBusy(id, () => api.uninstall(id, configFolders));
  if (!warnings) return;
  state.uninstalling = null;
  delete state.checks[id];
  await refreshApps();
  showWarnings(warnings);
}

export async function saveLaunchOptions(id: string, launch: LaunchOptions, linkToBin: boolean) {
  const outcome = await whileBusy(id, () => api.setLaunchOptions(id, launch, linkToBin));
  if (!outcome) return;
  replaceApp(outcome.app);
  showWarnings(outcome.warnings);
}

export async function saveUpdateSource(id: string, source: UpdateSource | null) {
  const app = await whileBusy(id, () => api.setUpdateSource(id, source));
  if (!app) return;
  replaceApp(app);
  delete state.checks[id];
}

/** Failures stay with the app instead of the notice: one unreachable source must not hide the rest. */
export async function checkUpdate(id: string) {
  state.busy.push(id);
  try {
    state.checks[id] = await api.checkUpdate(id);
    // A check can learn the installed version from a published checksum.
    const refreshed = (await api.listApps()).find((app) => app.id === id);
    if (refreshed) replaceApp(refreshed);
  } catch (error) {
    state.checks[id] = { error: errorMessage(error) };
  } finally {
    state.busy.splice(state.busy.indexOf(id), 1);
  }
}

/** One after another: GitHub allows 60 anonymous API calls an hour, so no bursts. */
export async function checkAllUpdates() {
  for (const app of state.apps.filter((app) => app.updateSource)) {
    await checkUpdate(app.id);
  }
}

export async function update(id: string) {
  const outcome = await whileBusy(id, () => api.update(id));
  if (!outcome) return;
  replaceApp(outcome.app);
  const previous = state.checks[id];
  state.checks[id] = {
    status: "upToDate",
    latestVersion: outcome.app.version,
    fileName: previous && "fileName" in previous ? previous.fileName : "",
  };
  const name = outcome.app.name;
  state.notice = outcome.updated
    ? [`${name} updated${outcome.app.version ? ` to ${outcome.app.version}` : ""}.`, ...outcome.warnings].join(" ")
    : `${name} is already the newest version.`;
}

export async function updateAll() {
  for (const app of availableUpdates.value) {
    await update(app.id);
  }
}
