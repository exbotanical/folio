<script setup lang="ts">
import { computed, ref, watch } from 'vue'

const props = withDefaults(
  defineProps<{
    /** The edition whose cover the server keeps, or none. */
    edition: null | number | undefined
    /** The title, whose initials the placeholder shows. */
    title: string
    size?: 'large' | 'small'
  }>(),
  { size: 'small' },
)

const failed = ref(false)
watch(
  () => props.edition,
  () => {
    failed.value = false
  },
)

const initials = computed(() =>
  props.title
    .split(/\s+/)
    .flatMap(word => /\p{L}/u.exec(word)?.[0] ?? [])
    .slice(0, 2)
    .join('')
    .toUpperCase(),
)
</script>

<template>
  <img
    v-if="edition != null && !failed"
    :src="`/api/editions/${String(edition)}/cover`"
    alt=""
    class="cover"
    :class="size"
    loading="lazy"
    @error="failed = true"
  />
  <span v-else class="cover placeholder" :class="size" data-test="cover-placeholder">
    <span aria-hidden="true">{{ initials }}</span>
  </span>
</template>

<style scoped>
.cover {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--line);
  border-radius: 0.25rem;
  object-fit: cover;
}

.small {
  width: 2.25rem;
  height: 3.25rem;
  font-size: 0.875rem;
}

.large {
  width: 7rem;
  height: 10rem;
  font-size: 1.75rem;
}

.placeholder {
  background: var(--surface-2);
  color: var(--text-2);
  font-family: Georgia, 'Times New Roman', serif;
  font-weight: 700;
}
</style>
