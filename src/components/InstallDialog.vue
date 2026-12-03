<script setup lang="ts">
import { ref } from "vue";
import { Download, LoaderCircle } from "lucide-vue-next";
import AppIcon from "./AppIcon.vue";
import LaunchOptionsFields from "./LaunchOptionsFields.vue";
import ModalDialog from "./ModalDialog.vue";
import SourceEditor from "./SourceEditor.vue";
import { INSTALL_KEY, install, isBusy, state } from "../store";
import type { Candidate, LaunchOptions, UpdateSource } from "../types";

const props = defineProps<{ candidate: Candidate }>();

const launch = ref<LaunchOptions>({ ...props.candidate.suggestedLaunch });
const linkToBin = ref(false);
const source = ref<UpdateSource | null>(props.candidate.suggestedSource);
</script>

<template>
  <ModalDialog title="Install AppImage" @close="state.candidate = null">
    <div class="identity">
      <AppIcon :src="candidate.iconDataUrl" :name="candidate.name" :size="44" />
      <div class="identity-text">
        <span class="name">{{ candidate.name }}</span>
        <span v-if="candidate.comment" class="muted">{{ candidate.comment }}</span>
        <span class="mono muted path">{{ candidate.path }}</span>
      </div>
    </div>

    <section>
      <h2>Launch</h2>
      <LaunchOptionsFields v-model:launch="launch" v-model:link-to-bin="linkToBin" :can-mount="candidate.canMount" />
    </section>

    <section>
      <h2>Updates</h2>
      <p v-if="candidate.updateInfo" class="muted small">
        Embedded update info: <span class="mono">{{ candidate.updateInfo }}</span>
      </p>
      <p v-else class="muted small">The file has no embedded update info. Enter where new versions are published.</p>
      <SourceEditor v-model="source" />
    </section>

    <template #footer>
      <button class="pill" @click="state.candidate = null">Cancel</button>
      <button class="pill active" :disabled="isBusy(INSTALL_KEY)" @click="install(linkToBin, launch, source)">
        <LoaderCircle v-if="isBusy(INSTALL_KEY)" :size="14" class="spin" />
        <Download v-else :size="14" />
        Install
      </button>
    </template>
  </ModalDialog>
</template>

<style scoped>
.identity {
  display: flex;
  gap: 12px;
  align-items: center;
  margin-bottom: 6px;
}

.identity-text {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.name {
  font-size: 15px;
  font-weight: 500;
}

.path {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

section {
  margin-top: 12px;
  padding-top: 10px;
  border-top: 1px solid var(--panel-border);
}

h2 {
  margin: 0 0 4px;
  font-size: 12px;
  font-weight: 500;
  color: var(--text-2);
}

.small {
  margin: 0 0 8px;
  font-size: 12px;
  overflow-wrap: anywhere;
}
</style>
