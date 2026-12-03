<script setup lang="ts">
import { state } from "../store";
import type { LaunchOptions } from "../types";

/** `canMount` is known for a file being installed; installed apps leave it out. */
defineProps<{ canMount?: boolean }>();
const launch = defineModel<LaunchOptions>("launch", { required: true });
const linkToBin = defineModel<boolean>("linkToBin", { required: true });
</script>

<template>
  <div class="launch-fields">
    <label class="check">
      <input v-model="linkToBin" type="checkbox" />
      <span>Link into {{ state.status?.paths.binDir ?? "~/.local/bin" }}</span>
      <span class="hint">
        Starts the app from a terminal by its id.
        <span v-if="state.status && !state.status.system.binDirOnPath" class="warn">That folder is not on your PATH.</span>
      </span>
    </label>
    <label class="check">
      <input
        type="checkbox"
        :checked="launch.extractAndRun"
        @change="launch = { ...launch, extractAndRun: ($event.target as HTMLInputElement).checked }"
      />
      <span>Run without FUSE (--appimage-extract-and-run)</span>
      <span class="hint" :class="{ warn: canMount === false }">
        <template v-if="canMount === false">This AppImage cannot mount itself here; its runtime needs a libfuse2 the system lacks. </template>
        Unpacks the app to a temporary folder at every start, which is slower. Applies to the menu entry, not the link.
      </span>
    </label>
    <label class="check">
      <input
        type="checkbox"
        :checked="launch.noSandbox"
        @change="launch = { ...launch, noSandbox: ($event.target as HTMLInputElement).checked }"
      />
      <span>Disable the Chromium sandbox (--no-sandbox)</span>
      <span class="hint" :class="{ warn: state.status?.system.userNamespacesRestricted }">
        For Electron apps only.
        <template v-if="state.status?.system.userNamespacesRestricted">
          AppArmor restricts user namespaces on this system, so Electron apps usually fail to start without it.
        </template>
      </span>
    </label>
  </div>
</template>

<style scoped>
.launch-fields {
  display: flex;
  flex-direction: column;
}
</style>
