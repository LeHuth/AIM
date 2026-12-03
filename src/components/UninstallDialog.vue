<script setup lang="ts">
import { onMounted, ref } from "vue";
import { LoaderCircle, Trash2 } from "lucide-vue-next";
import ModalDialog from "./ModalDialog.vue";
import { api } from "../api";
import { errorMessage, isBusy, state, uninstall } from "../store";
import type { InstalledApp } from "../types";

const props = defineProps<{ app: InstalledApp }>();

const folders = ref<string[]>([]);
const chosen = ref<string[]>([]);
const foldersError = ref<string | null>(null);

const files = [props.app.appimage, props.app.desktopFile, props.app.icon, props.app.binLink].filter(
  (file): file is string => file !== null,
);

onMounted(async () => {
  try {
    folders.value = await api.configFolders(props.app.id);
  } catch (error) {
    foldersError.value = errorMessage(error);
  }
});
</script>

<template>
  <ModalDialog :title="`Uninstall ${app.name}`" @close="state.uninstalling = null">
    <p class="muted">These files are deleted:</p>
    <ul class="files mono">
      <li v-for="file in files" :key="file">{{ file }}</li>
    </ul>

    <template v-if="folders.length">
      <p class="muted">
        These configuration folders look like they belong to {{ app.name }}. AIM cannot know for sure; tick only the ones
        you want deleted.
      </p>
      <label v-for="folder in folders" :key="folder" class="check">
        <input v-model="chosen" type="checkbox" :value="folder" />
        <span class="mono">{{ folder }}</span>
      </label>
    </template>
    <p v-else-if="foldersError" class="field-error">{{ foldersError }}</p>
    <p v-else class="muted">No configuration folder in {{ state.status?.paths.configDir ?? "~/.config" }} matches its name.</p>

    <template #footer>
      <button class="pill" @click="state.uninstalling = null">Cancel</button>
      <button class="pill active danger" :disabled="isBusy(app.id)" @click="uninstall(app.id, chosen)">
        <LoaderCircle v-if="isBusy(app.id)" :size="14" class="spin" />
        <Trash2 v-else :size="14" />
        Uninstall
      </button>
    </template>
  </ModalDialog>
</template>

<style scoped>
p {
  margin: 0 0 6px;
}

.files {
  margin: 0 0 12px;
  padding-left: 18px;
  overflow-wrap: anywhere;
}
</style>
