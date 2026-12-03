<script setup lang="ts">
import { onBeforeUnmount } from "vue";
import { X } from "lucide-vue-next";

defineProps<{ title: string }>();
const emit = defineEmits<{ close: [] }>();

function closeOnEscape(event: KeyboardEvent) {
  if (event.key === "Escape") emit("close");
}

document.addEventListener("keydown", closeOnEscape);
onBeforeUnmount(() => document.removeEventListener("keydown", closeOnEscape));
</script>

<template>
  <div class="backdrop" @mousedown.self="emit('close')">
    <div class="dialog card" role="dialog" :aria-label="title">
      <div class="card-header">
        <span class="card-title">{{ title }}</span>
        <span class="spacer" />
        <button class="icon-button" title="Close" @click="emit('close')"><X :size="13" /></button>
      </div>
      <slot />
      <div class="footer">
        <slot name="footer" />
      </div>
    </div>
  </div>
</template>

<style scoped>
.backdrop {
  position: absolute;
  inset: 0;
  z-index: 5;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(245, 245, 246, 0.72);
}

.dialog {
  width: min(560px, 100%);
  max-height: 100%;
  overflow: auto;
  box-shadow: 0 12px 40px rgba(0, 0, 0, 0.12);
}

.footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 14px;
}
</style>
