<script setup lang="ts">
defineProps<{ src: string | null; name: string; size: number }>();
</script>

<template>
  <img v-if="src" class="app-icon" :src="src" :width="size" :height="size" alt="" />
  <span v-else class="app-icon placeholder" :style="{ width: `${size}px`, height: `${size}px`, fontSize: `${size * 0.5}px` }">
    {{ name.charAt(0).toUpperCase() }}
  </span>
</template>

<style scoped>
.app-icon {
  flex: none;
  object-fit: contain;
}

.placeholder {
  display: inline-grid;
  place-items: center;
  border-radius: 22%;
  background: var(--selected);
  color: var(--text-2);
  font-weight: 500;
  line-height: 1;
}
</style>
