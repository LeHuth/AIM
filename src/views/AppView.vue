<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { RotateCcw, Save, Trash2 } from "lucide-vue-next";
import AppIcon from "../components/AppIcon.vue";
import LaunchOptionsFields from "../components/LaunchOptionsFields.vue";
import SourceEditor from "../components/SourceEditor.vue";
import UpdateAction from "../components/UpdateAction.vue";
import { isBusy, saveLaunchOptions, saveUpdateSource, state } from "../store";
import { formatDate } from "../format";
import type { InstalledApp, LaunchOptions, UpdateSource } from "../types";

const props = defineProps<{ app: InstalledApp }>();

const launch = ref<LaunchOptions>({ ...props.app.launch });
const linkToBin = ref(props.app.binLink !== null);
const source = ref<UpdateSource | null>(props.app.updateSource);

// Saved changes come back as a new app object; the form follows it.
watch(
  () => props.app,
  (app) => {
    launch.value = { ...app.launch };
    linkToBin.value = app.binLink !== null;
    source.value = app.updateSource;
  },
);

const launchEdited = computed(
  () =>
    launch.value.noSandbox !== props.app.launch.noSandbox ||
    launch.value.extractAndRun !== props.app.launch.extractAndRun ||
    linkToBin.value !== (props.app.binLink !== null),
);
const sourceEdited = computed(() => JSON.stringify(source.value) !== JSON.stringify(props.app.updateSource));

function revertLaunch() {
  launch.value = { ...props.app.launch };
  linkToBin.value = props.app.binLink !== null;
}

const files = computed(() =>
  [
    ["AppImage", props.app.appimage],
    ["Menu entry", props.app.desktopFile],
    ["Icon", props.app.icon],
    ["Link", props.app.binLink],
  ].filter((entry): entry is [string, string] => entry[1] !== null),
);
</script>

<template>
  <div class="app-view">
    <div class="card header">
      <AppIcon :src="app.iconDataUrl" :name="app.name" :size="52" />
      <div class="identity">
        <h1>{{ app.name }}</h1>
        <span v-if="app.comment" class="muted">{{ app.comment }}</span>
        <span class="meta">
          {{ app.version ?? "Version unknown" }} · installed {{ formatDate(app.installedAt) }}
          <template v-if="app.updatedAt"> · updated {{ formatDate(app.updatedAt) }}</template>
        </span>
      </div>
      <div class="actions">
        <UpdateAction :app="app" />
        <button class="pill danger" :disabled="isBusy(app.id)" @click="state.uninstalling = app">
          <Trash2 :size="13" /> Uninstall
        </button>
      </div>
    </div>

    <div class="columns">
      <div class="card">
        <div class="card-header">
          <span class="card-title">Launch</span>
          <span class="spacer" />
          <button class="icon-button" title="Revert" :disabled="!launchEdited" @click="revertLaunch">
            <RotateCcw :size="13" />
          </button>
          <button
            class="pill"
            :class="{ active: launchEdited }"
            :disabled="!launchEdited || isBusy(app.id)"
            @click="saveLaunchOptions(app.id, launch, linkToBin)"
          >
            <Save :size="13" /> Save
          </button>
        </div>
        <LaunchOptionsFields v-model:launch="launch" v-model:link-to-bin="linkToBin" />
      </div>

      <div class="card">
        <div class="card-header">
          <span class="card-title">Update source</span>
          <span class="spacer" />
          <button class="icon-button" title="Revert" :disabled="!sourceEdited" @click="source = app.updateSource">
            <RotateCcw :size="13" />
          </button>
          <button
            class="pill"
            :class="{ active: sourceEdited }"
            :disabled="!sourceEdited || isBusy(app.id)"
            @click="saveUpdateSource(app.id, source)"
          >
            <Save :size="13" /> Save
          </button>
        </div>
        <SourceEditor v-model="source" />
        <p v-if="app.embeddedUpdateInfo" class="embedded muted">
          Embedded update info: <span class="mono">{{ app.embeddedUpdateInfo }}</span>
        </p>
      </div>
    </div>

    <div class="card">
      <div class="card-header"><span class="card-title">Files</span></div>
      <dl class="files">
        <template v-for="[label, path] in files" :key="label">
          <dt class="muted">{{ label }}</dt>
          <dd class="mono">{{ path }}</dd>
        </template>
        <dt class="muted">SHA-256</dt>
        <dd class="mono">{{ app.sha256 }}</dd>
      </dl>
    </div>
  </div>
</template>

<style scoped>
.app-view {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.header {
  display: flex;
  align-items: center;
  gap: 14px;
}

.identity {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
}

h1 {
  margin: 0;
  font-size: 18px;
  font-weight: 500;
}

.meta {
  color: var(--text-3);
  font-size: 12px;
}

.actions {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.columns {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(340px, 1fr));
  gap: 12px;
}

.embedded {
  margin: 10px 0 0;
  font-size: 12px;
  overflow-wrap: anywhere;
}

.files {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 6px 16px;
  margin: 0;
}

.files dd {
  margin: 0;
  overflow-wrap: anywhere;
}
</style>
