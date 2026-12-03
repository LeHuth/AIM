<script setup lang="ts">
import { computed } from "vue";
import { CircleAlert, CircleCheck } from "lucide-vue-next";
import type { Status } from "../types";

const props = defineProps<{ status: Status }>();

const checks = computed(() => {
  const system = props.status.system;
  return [
    {
      ok: system.fuseDevice && system.fusermount,
      label: "FUSE",
      detail: system.fuseDevice && system.fusermount
        ? "/dev/fuse and fusermount are available, so AppImages can mount themselves."
        : "AppImages cannot mount themselves here. AIM installs them with --appimage-extract-and-run.",
    },
    {
      ok: system.libfuse2,
      label: "libfuse2",
      detail: system.libfuse2
        ? "Installed, so AppImages with an older runtime work as well."
        : "Not installed. AppImages with an older runtime need it; AIM detects them and installs them with --appimage-extract-and-run.",
    },
    {
      ok: !system.userNamespacesRestricted,
      label: "User namespaces",
      detail: system.userNamespacesRestricted
        ? "AppArmor restricts unprivileged user namespaces. Electron apps usually need --no-sandbox (or an AppArmor profile) to start."
        : "Not restricted; Electron apps can use their sandbox.",
    },
    {
      ok: system.updateDesktopDatabase,
      label: "update-desktop-database",
      detail: system.updateDesktopDatabase
        ? "Found; AIM refreshes the menu cache after each change."
        : "Not found. Most desktops still pick up new menu entries on their own.",
    },
    {
      ok: system.binDirOnPath,
      label: "Links folder on PATH",
      detail: system.binDirOnPath
        ? `${props.status.paths.binDir} is on your PATH.`
        : `${props.status.paths.binDir} is not on your PATH, so linked apps don't start by name in a terminal.`,
    },
  ];
});

const folders = computed(() => [
  ["AppImages", props.status.paths.appsDir],
  ["Menu entries", props.status.paths.applicationsDir],
  ["Icons", props.status.paths.iconsDir],
  ["Links", props.status.paths.binDir],
  ["Configuration (searched on uninstall)", props.status.paths.configDir],
  ["AIM data (manifest.json)", props.status.paths.dataDir],
]);
</script>

<template>
  <div class="system">
    <div class="card">
      <div class="card-header"><span class="card-title">This system</span></div>
      <div v-for="check in checks" :key="check.label" class="check-row">
        <component :is="check.ok ? CircleCheck : CircleAlert" :size="16" :class="check.ok ? 'status-good' : 'status-warn'" />
        <span class="check-label">{{ check.label }}</span>
        <span class="muted">{{ check.detail }}</span>
      </div>
    </div>
    <div class="card">
      <div class="card-header"><span class="card-title">Folders</span></div>
      <dl class="folders">
        <template v-for="[label, path] in folders" :key="label">
          <dt class="muted">{{ label }}</dt>
          <dd class="mono">{{ path }}</dd>
        </template>
      </dl>
    </div>
  </div>
</template>

<style scoped>
.system {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.check-row {
  display: grid;
  grid-template-columns: 16px 190px 1fr;
  align-items: start;
  gap: 10px;
  padding: 7px 0;
  border-bottom: 1px solid var(--panel-border);
}

.check-row:last-child {
  border-bottom: 0;
}

.check-row svg {
  margin-top: 1px;
}

.check-label {
  font-weight: 500;
}

.folders {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 6px 16px;
  margin: 0;
}

.folders dd {
  margin: 0;
  overflow-wrap: anywhere;
}
</style>
