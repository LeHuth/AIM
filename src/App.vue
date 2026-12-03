<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { ChevronRight, FileUp, X } from "lucide-vue-next";
import AppSidebar from "./components/AppSidebar.vue";
import EmptyState from "./components/EmptyState.vue";
import InstallDialog from "./components/InstallDialog.vue";
import UninstallDialog from "./components/UninstallDialog.vue";
import AppView from "./views/AppView.vue";
import UpdatesView from "./views/UpdatesView.vue";
import SystemView from "./views/SystemView.vue";
import { errorMessage, openInstallDialog, refreshApps, refreshStatus, selectedApp, state, type View } from "./store";
import { listenForDroppedFiles } from "./pickFiles";

const dropHover = ref(false);

const viewLabels: Record<View, string> = { app: "Apps", updates: "Updates", system: "System" };
const crumbCurrent = computed(() => (state.view === "app" ? (selectedApp.value?.name ?? "Apps") : viewLabels[state.view]));

// The view lives in the URL hash so a reload keeps it.
const hashView = window.location.hash.slice(1);
if (hashView in viewLabels) state.view = hashView as View;
watch(
  () => state.view,
  (view) => history.replaceState(null, "", `#${view}`),
);

onMounted(async () => {
  try {
    await Promise.all([refreshApps(), refreshStatus()]);
  } catch (error) {
    state.notice = errorMessage(error);
  }
  await listenForDroppedFiles(
    (path) => openInstallDialog(path),
    (hovering) => (dropHover.value = hovering),
  );
});
</script>

<template>
  <div class="layout">
    <AppSidebar />
    <main class="panel">
      <header class="topbar">
        <span class="crumb">AIM</span>
        <ChevronRight :size="14" class="crumb-separator" />
        <span class="crumb current">{{ crumbCurrent }}</span>
        <span v-if="state.view === 'app' && selectedApp" class="crumb-meta mono">{{ selectedApp.id }}</span>
      </header>

      <div v-if="state.notice" class="notice">
        <span>{{ state.notice }}</span>
        <button class="icon-button" @click="state.notice = null"><X :size="13" /></button>
      </div>

      <Transition name="fade">
        <div v-if="state.busy.length" class="progress" role="progressbar" aria-label="Working"><span /></div>
      </Transition>

      <section class="content">
        <Transition name="swap" mode="out-in">
          <SystemView v-if="state.view === 'system' && state.status" key="system" :status="state.status" />
          <UpdatesView v-else-if="state.view === 'updates'" key="updates" />
          <AppView v-else-if="selectedApp" :key="selectedApp.id" :app="selectedApp" />
          <EmptyState v-else-if="!state.apps.length" key="empty" />
        </Transition>
      </section>

      <InstallDialog v-if="state.candidate" :key="state.candidate.path" :candidate="state.candidate" />
      <UninstallDialog v-if="state.uninstalling" :key="state.uninstalling.id" :app="state.uninstalling" />

      <div v-if="dropHover" class="drop-overlay">
        <FileUp :size="22" />
        Drop an AppImage to install it
      </div>
    </main>
  </div>
</template>

<style scoped>
.layout {
  display: flex;
  height: 100%;
}

.panel {
  position: relative;
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
  margin: 8px 8px 8px 0;
  border: 1px solid var(--panel-border);
  border-radius: 10px;
  background: var(--panel);
  box-shadow: 0 1px 4px rgba(0, 0, 0, 0.03);
  overflow: hidden;
}

.topbar {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 46px;
  padding: 0 18px;
  border-bottom: 1px solid var(--panel-border);
  flex: none;
}

.crumb {
  color: var(--text-2);
}

.crumb.current {
  color: var(--text-1);
  font-weight: 500;
}

.crumb-separator {
  color: var(--text-3);
}

.crumb-meta {
  margin-left: auto;
  color: var(--text-3);
}

.notice {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin: 10px 14px 0;
  padding: 8px 12px;
  border-radius: 8px;
  background: var(--band);
  border: 1px solid var(--panel-border);
  overflow-wrap: anywhere;
}

.content {
  flex: 1;
  overflow: auto;
  padding: 10px 14px 16px;
}

.progress {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  height: 2px;
  overflow: hidden;
  z-index: 6;
}

.progress span {
  position: absolute;
  inset: 0 auto 0 0;
  width: 35%;
  background: var(--text-2);
  animation: progress-slide 1.1s ease-in-out infinite;
}

@keyframes progress-slide {
  from {
    transform: translateX(-100%);
  }
  to {
    transform: translateX(300%);
  }
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity 200ms ease;
}

.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}

.drop-overlay {
  position: absolute;
  inset: 0;
  z-index: 7;
  display: grid;
  place-content: center;
  justify-items: center;
  gap: 8px;
  background: var(--panel);
  border: 2px dashed var(--focus);
  border-radius: 10px;
  color: var(--text-2);
  font-weight: 500;
}
</style>
