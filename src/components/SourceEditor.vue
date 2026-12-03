<script setup lang="ts">
import { reactive, watch } from "vue";
import type { UpdateSource } from "../types";

type Kind = "none" | "github" | "url";

const source = defineModel<UpdateSource | null>({ required: true });

// Holds every field at once, so switching the kind back and forth keeps what was typed.
const form = reactive({ kind: "none" as Kind, owner: "", repo: "", assetPattern: "", url: "" });

function load(value: UpdateSource | null) {
  form.kind = value?.type ?? "none";
  if (value?.type === "github") Object.assign(form, { owner: value.owner, repo: value.repo, assetPattern: value.assetPattern });
  if (value?.type === "url") form.url = value.url;
}

function current(): UpdateSource | null {
  if (form.kind === "github") {
    return { type: "github", owner: form.owner.trim(), repo: form.repo.trim(), assetPattern: form.assetPattern.trim() };
  }
  if (form.kind === "url") return { type: "url", url: form.url.trim() };
  return null;
}

load(source.value);
watch(source, (value) => {
  if (JSON.stringify(value) !== JSON.stringify(current())) load(value);
});
watch(form, () => (source.value = current()));
</script>

<template>
  <div class="source-editor">
    <div class="segmented" role="radiogroup" aria-label="Update source">
      <button :class="{ active: form.kind === 'none' }" @click="form.kind = 'none'">None</button>
      <button :class="{ active: form.kind === 'github' }" @click="form.kind = 'github'">GitHub release</button>
      <button :class="{ active: form.kind === 'url' }" @click="form.kind = 'url'">URL</button>
    </div>
    <div v-if="form.kind === 'github'" class="github">
      <label class="field">
        <span class="field-label">Owner</span>
        <input v-model="form.owner" class="text-input" placeholder="obsidianmd" spellcheck="false" />
      </label>
      <label class="field">
        <span class="field-label">Repository</span>
        <input v-model="form.repo" class="text-input" placeholder="obsidian-releases" spellcheck="false" />
      </label>
      <label class="field wide">
        <span class="field-label">Asset pattern (* and ? wildcards)</span>
        <input v-model="form.assetPattern" class="text-input mono" placeholder="Obsidian-*.AppImage" spellcheck="false" />
      </label>
      <p class="hint muted wide">AIM installs the matching asset of the latest release that is not a prerelease.</p>
    </div>
    <div v-else-if="form.kind === 'url'" class="url">
      <label class="field">
        <span class="field-label">Download URL (https)</span>
        <input v-model="form.url" class="text-input mono" placeholder="https://example.com/app-latest.AppImage" spellcheck="false" />
      </label>
      <p class="hint muted">
        AIM compares the server's ETag or Last-Modified header; without either it downloads and compares checksums.
      </p>
    </div>
  </div>
</template>

<style scoped>
.source-editor {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.segmented {
  align-self: flex-start;
}

.github {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 8px 10px;
}

.wide {
  grid-column: 1 / -1;
}

.url {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.hint {
  margin: 0;
  font-size: 12px;
}
</style>
