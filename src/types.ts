// Mirrors the serialized types of aim-core (camelCase).

export interface LaunchOptions {
  noSandbox: boolean;
  extractAndRun: boolean;
}

export type UpdateSource =
  | { type: "github"; owner: string; repo: string; assetPattern: string }
  | { type: "url"; url: string };

export interface InstalledApp {
  id: string;
  name: string;
  comment: string | null;
  startupWmClass: string | null;
  version: string | null;
  appimage: string;
  desktopFile: string;
  icon: string | null;
  binLink: string | null;
  launch: LaunchOptions;
  updateSource: UpdateSource | null;
  embeddedUpdateInfo: string | null;
  remoteMarker: string | null;
  sha256: string;
  installedAt: number;
  updatedAt: number | null;
  iconDataUrl: string | null;
}

export interface Candidate {
  path: string;
  name: string;
  comment: string | null;
  iconDataUrl: string | null;
  updateInfo: string | null;
  suggestedSource: UpdateSource | null;
  suggestedLaunch: LaunchOptions;
  needsLibfuse2: boolean;
  canMount: boolean;
}

export interface ChangeOutcome {
  app: InstalledApp;
  warnings: string[];
}

export interface UpdateOutcome extends ChangeOutcome {
  updated: boolean;
}

export interface UpdateCheck {
  status: "upToDate" | "available" | "unknown";
  latestVersion: string | null;
  fileName: string;
}

export interface Paths {
  appsDir: string;
  applicationsDir: string;
  iconsDir: string;
  binDir: string;
  configDir: string;
  dataDir: string;
}

export interface SystemStatus {
  fuseDevice: boolean;
  fusermount: boolean;
  libfuse2: boolean;
  userNamespacesRestricted: boolean;
  updateDesktopDatabase: boolean;
  binDirOnPath: boolean;
}

export interface Status {
  paths: Paths;
  system: SystemStatus;
}
