<script setup lang="ts">
import { computed } from "vue";
import { ArrowDownToLine, RefreshCw } from "lucide-vue-next";
import AppIcon from "../components/AppIcon.vue";
import UpdateAction from "../components/UpdateAction.vue";
import { availableUpdates, checkAllUpdates, selectApp, state, updateAll } from "../store";
import { sourceLabel } from "../format";

const anyBusy = computed(() => state.busy.length > 0);
const withSource = computed(() => state.apps.filter((app) => app.updateSource));
</script>

<template>
  <div class="updates">
    <div class="toolbar">
      <span class="muted">{{ withSource.length }} of {{ state.apps.length }} apps have an update source.</span>
      <span class="spacer" />
      <button class="pill" :disabled="anyBusy || !withSource.length" @click="checkAllUpdates">
        <RefreshCw :size="13" /> Check all
      </button>
      <button class="pill active" :disabled="anyBusy || !availableUpdates.length" @click="updateAll">
        <ArrowDownToLine :size="13" /> Update all ({{ availableUpdates.length }})
      </button>
    </div>
    <div class="card list">
      <div v-for="app in state.apps" :key="app.id" class="row">
        <button class="app" @click="selectApp(app.id)">
          <AppIcon :src="app.iconDataUrl" :name="app.name" :size="24" />
          <span class="name">{{ app.name }}</span>
        </button>
        <span class="version muted">{{ app.version ?? "—" }}</span>
        <span class="source muted" :title="sourceLabel(app.updateSource)">{{ sourceLabel(app.updateSource) }}</span>
        <UpdateAction :app="app" />
      </div>
      <p v-if="!state.apps.length" class="muted empty">No apps installed.</p>
    </div>
    <p class="note muted">
      GitHub allows 60 update checks an hour without an account, so AIM checks only when you ask.
    </p>
  </div>
</template>

<style scoped>
.updates {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.toolbar {
  display: flex;
  align-items: center;
  gap: 8px;
}

.spacer {
  flex: 1;
}

.list {
  padding: 4px 8px;
}

.row {
  display: grid;
  grid-template-columns: minmax(160px, 1.2fr) minmax(70px, 0.5fr) minmax(120px, 1fr) minmax(200px, 1.3fr);
  align-items: center;
  gap: 12px;
  min-height: 44px;
  padding: 4px 6px;
  border-bottom: 1px solid var(--panel-border);
}

.row:last-child {
  border-bottom: 0;
}

.app {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  border: 0;
  background: none;
  padding: 0;
  text-align: left;
}

.name {
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.app:hover .name {
  text-decoration: underline;
}

.source,
.version {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
}

.empty {
  padding: 10px 6px;
  margin: 0;
}

.note {
  margin: 0;
  font-size: 12px;
}
</style>
