<script setup lang="ts">
import { ref } from "vue";
import { ChevronDown, Cpu, LoaderCircle, Plus, RefreshCw } from "lucide-vue-next";
import AppIcon from "./AppIcon.vue";
import { INSTALL_KEY, availableUpdates, isBusy, openInstallDialog, selectApp, state, type View } from "../store";
import { pickAppImage } from "../pickFiles";

const appsOpen = ref(true);

const navigation: { view: View; label: string; icon: typeof Cpu }[] = [
  { view: "updates", label: "Updates", icon: RefreshCw },
  { view: "system", label: "System", icon: Cpu },
];

async function pickAndInstall() {
  const path = await pickAppImage();
  if (path) await openInstallDialog(path);
}
</script>

<template>
  <aside class="sidebar">
    <div class="workspace">
      <span class="workspace-name">AIM</span>
      <span class="workspace-sub">AppImage manager</span>
    </div>

    <nav class="group">
      <button
        v-for="item in navigation"
        :key="item.view"
        class="nav-item"
        :class="{ active: state.view === item.view }"
        @click="state.view = item.view"
      >
        <component :is="item.icon" :size="15" :stroke-width="1.8" />
        {{ item.label }}
        <span v-if="item.view === 'updates' && availableUpdates.length" class="badge">{{ availableUpdates.length }}</span>
      </button>
    </nav>

    <div class="group">
      <div class="group-header">
        <button class="group-title" @click="appsOpen = !appsOpen">
          Apps <ChevronDown :size="12" :class="{ collapsed: !appsOpen }" />
        </button>
        <button class="group-action" title="Install an AppImage" :disabled="isBusy(INSTALL_KEY)" @click="pickAndInstall">
          <LoaderCircle v-if="isBusy(INSTALL_KEY)" :size="14" class="spin" />
          <Plus v-else :size="14" />
        </button>
      </div>
      <TransitionGroup v-if="appsOpen" name="app-list" tag="div" class="app-list">
        <button
          v-for="app in state.apps"
          :key="app.id"
          class="nav-item app"
          :class="{ active: state.view === 'app' && app.id === state.selectedAppId }"
          :title="app.appimage"
          @click="selectApp(app.id)"
        >
          <AppIcon :src="app.iconDataUrl" :name="app.name" :size="18" />
          <span class="app-label">
            <span class="app-name">{{ app.name }}</span>
            <span v-if="app.version" class="app-version">{{ app.version }}</span>
          </span>
          <LoaderCircle v-if="isBusy(app.id)" :size="13" class="spin muted" />
        </button>
      </TransitionGroup>
    </div>
  </aside>
</template>

<style scoped>
.sidebar {
  display: flex;
  flex-direction: column;
  gap: 18px;
  width: 244px;
  flex: none;
  padding: 14px 10px 12px 14px;
  overflow-y: auto;
}

.workspace {
  display: flex;
  align-items: baseline;
  gap: 8px;
  padding: 2px 4px;
}

.workspace-name {
  font-weight: 600;
  font-size: 14px;
}

.workspace-sub {
  color: var(--text-3);
  font-size: 12px;
}

.group {
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.group-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding-right: 4px;
}

.group-action {
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  margin-bottom: 4px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--text-2);
}

.group-action:hover:not(:disabled) {
  background: var(--hover);
  color: var(--text-1);
}

.group-title {
  display: flex;
  align-items: center;
  gap: 4px;
  border: 0;
  background: none;
  padding: 2px 6px 6px;
  color: var(--text-2);
  font-size: 12px;
  font-weight: 500;
}

.group-title .collapsed {
  transform: rotate(-90deg);
}

.nav-item {
  display: flex;
  align-items: center;
  gap: 9px;
  min-height: 30px;
  padding: 4px 8px;
  border: 0;
  border-radius: var(--radius);
  background: transparent;
  color: var(--text-1);
  text-align: left;
  cursor: pointer;
}

.nav-item svg {
  color: var(--text-2);
  flex: none;
}

.nav-item:hover {
  background: var(--hover);
}

.nav-item.active {
  background: var(--selected);
  font-weight: 500;
}

.badge {
  margin-left: auto;
  min-width: 18px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--text-1);
  color: var(--panel);
  font-size: 11px;
  font-weight: 500;
  text-align: center;
}

.app-list {
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.app-list-enter-active {
  transition:
    opacity 280ms ease,
    transform 280ms cubic-bezier(0.2, 0.7, 0.2, 1);
}

.app-list-leave-active {
  transition: opacity 150ms ease;
  position: absolute;
}

.app-list-enter-from {
  opacity: 0;
  transform: translateY(-6px);
}

.app-list-leave-to {
  opacity: 0;
}

.app-list-move {
  transition: transform 280ms cubic-bezier(0.2, 0.7, 0.2, 1);
}

.app-label {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
  line-height: 1.25;
}

.app-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.app-version {
  color: var(--text-3);
  font-size: 11.5px;
  font-weight: 400;
}
</style>
