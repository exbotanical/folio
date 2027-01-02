<script setup lang="ts">
import { computed } from 'vue'

import { formatLabel } from '../../../lib/library/describe'

import type { FileFacts } from '../../../api/generated/types.gen'

const props = defineProps<{ facts: FileFacts }>()

const rows = computed(() =>
  [
    ['Format', formatLabel(props.facts.format)],
    ['Embedded title', props.facts.title],
    ['Embedded subtitle', props.facts.subtitle],
    ['Embedded creators', props.facts.creators.join('; ')],
    ['Embedded language', props.facts.language],
    ['Embedded publisher', props.facts.publisher],
    ['Embedded date', props.facts.date],
    ['ISBNs found', props.facts.isbns.join(', ')],
  ].flatMap(([label, value]) => (label && value ? [{ label, value }] : [])),
)
</script>

<template>
  <dl class="facts">
    <template v-for="row in rows" :key="row.label">
      <dt>{{ row.label }}</dt>
      <dd>{{ row.value }}</dd>
    </template>
  </dl>
</template>

<style scoped>
.facts {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 0.25rem 1rem;
  margin: 0.5rem 0;
}

dd {
  margin: 0;
}
</style>
