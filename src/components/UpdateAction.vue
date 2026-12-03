<script setup lang="ts">
import { computed } from "vue";
import { ArrowDownToLine, LoaderCircle, RefreshCw } from "lucide-vue-next";
import { checkUpdate, isBusy, state, update } from "../store";
import type { InstalledApp } from "../types";

const props = defineProps<{ app: InstalledApp }>();

const check = computed(() => state.checks[props.app.id]);
const label = computed(() => {
  const result = check.value;
  if (!props.app.updateSource) return { text: "No update source", tone: "muted" };
  if (!result) return { text: "Not checked", tone: "muted" };
  if ("error" in result) return { text: result.error, tone: "status-bad" };
  if (result.status === "upToDate") return { text: "Up to date", tone: "status-good" };
  if (result.status === "unknown") return { text: "Unknown, the server sends no version marker", tone: "status-warn" };
  return { text: `${result.latestVersion ?? "New version"} available`, tone: "status-warn" };
});
// "Unknown" can only be resolved by downloading, so it offers the update as well.
const canUpdate = computed(() => {
  const result = check.value;
  return !!result && "status" in result && result.status !== "upToDate";
});
</script>

<template>
  <div class="update-action">
    <span class="label" :class="label.tone" :title="label.text">{{ label.text }}</span>
    <button v-if="canUpdate" class="pill active" :disabled="isBusy(app.id)" @click="update(app.id)">
      <LoaderCircle v-if="isBusy(app.id)" :size="13" class="spin" />
      <ArrowDownToLine v-else :size="13" />
      Update
    </button>
    <button v-else class="pill" :disabled="isBusy(app.id) || !app.updateSource" @click="checkUpdate(app.id)">
      <LoaderCircle v-if="isBusy(app.id)" :size="13" class="spin" />
      <RefreshCw v-else :size="13" />
      Check
    </button>
  </div>
</template>

<style scoped>
.update-action {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 10px;
  min-width: 0;
}

.label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
}
</style>
