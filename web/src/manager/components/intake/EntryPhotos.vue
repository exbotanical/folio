<script setup lang="ts">
import { entryTitle, photoUrl } from './describe'

import type { IntakeEntryView } from '../../../api/generated/types.gen'

defineProps<{ entry: IntakeEntryView }>()
</script>

<template>
  <ul v-if="entry.photos.length > 0" class="photos" aria-label="Photos">
    <li v-for="(_, index) in entry.photos" :key="index">
      <a :href="photoUrl(entry, index)" target="_blank" rel="noopener">
        <img
          :src="photoUrl(entry, index)"
          :alt="`Photo ${String(index + 1)} of ${entryTitle(entry)}`"
          loading="lazy"
        />
      </a>
    </li>
  </ul>
</template>

<style scoped>
.photos {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  margin: 0.5rem 0 0;
  padding: 0;
  list-style: none;
}

img {
  display: block;
  width: 6rem;
  height: 8rem;
  object-fit: cover;
  border: 1px solid var(--line);
  border-radius: var(--radius-1);
}
</style>
