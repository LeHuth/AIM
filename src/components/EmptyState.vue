<script setup lang="ts">
import { Plus } from "lucide-vue-next";
import { isTauri } from "../api";
import { INSTALL_KEY, isBusy, openInstallDialog } from "../store";
import { pickAppImage } from "../pickFiles";

async function pickAndInstall() {
  const path = await pickAppImage();
  if (path) await openInstallDialog(path);
}
</script>

<template>
  <div class="empty">
    <h1>No AppImages installed</h1>
    <p class="muted">
      Installing moves the file to your Applications folder and adds it to the app menu.
    </p>
    <div class="actions">
      <button class="pill active" :disabled="isBusy(INSTALL_KEY)" @click="pickAndInstall">
        <Plus :size="14" /> Install AppImage…
      </button>
    </div>
    <p v-if="isTauri" class="hint">You can also drop an AppImage on the window.</p>
  </div>
</template>

<style scoped>
.empty {
  display: grid;
  justify-items: center;
  align-content: center;
  gap: 6px;
  height: 100%;
  text-align: center;
}

h1 {
  margin: 0;
  font-size: 20px;
  font-weight: 500;
}

p {
  margin: 0 0 14px;
}

.hint {
  margin-top: 12px;
  color: var(--text-3);
  font-size: 12px;
}

.actions {
  display: flex;
  gap: 8px;
}
</style>
