<script setup lang="ts">
import { TabsContent, TabsList, TabsRoot, TabsTrigger } from 'reka-ui'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'

import { messageOf } from '../../api/client'
import { STATUSES, statusLabel } from '../components/intake/describe'
import EntryCard from '../components/intake/EntryCard.vue'
import { useIntakeEntries, useScan } from '../queries/intake'

import type { IntakeStatus } from '../../api/generated/types.gen'

type Filter = 'all' | IntakeStatus

const FILTERS: readonly Filter[] = ['all', ...STATUSES]

// The queue changes without a click while the server watches the inbox and files confident
// entries, so the view reloads it this often.
const REFRESH_MS = 10_000

const entries = useIntakeEntries()
const scan = useScan()
const filter = ref<Filter>('all')
let refresh: ReturnType<typeof setInterval> | undefined

onMounted(() => {
  refresh = setInterval(() => {
    void entries.refetch()
  }, REFRESH_MS)
})

onBeforeUnmount(() => {
  clearInterval(refresh)
})

const all = computed(() => entries.data.value ?? [])
const counts = computed(() => {
  const counted = new Map<Filter, number>([['all', all.value.length]])
  for (const entry of all.value) {
    counted.set(entry.status, (counted.get(entry.status) ?? 0) + 1)
  }
  return counted
})
const shown = computed(() =>
  filter.value === 'all'
    ? all.value
    : all.value.filter(entry => entry.status === filter.value),
)
const scanned = computed(() => {
  const count = scan.data.value?.entries.length
  if (count === undefined) {
    return ''
  }
  return count === 1
    ? 'The scan recorded 1 new entry.'
    : `The scan recorded ${String(count)} new entries.`
})

function filterLabel(value: Filter): string {
  return value === 'all' ? 'All' : statusLabel(value)
}

function selectFilter(value: number | string): void {
  const match = FILTERS.find(candidate => candidate === value)
  if (match) {
    filter.value = match
  }
}
</script>

<template>
  <h1 tabindex="-1">Intake</h1>
  <div class="actions toolbar">
    <button
      type="button"
      class="primary"
      :disabled="scan.isLoading.value"
      @click="scan.mutate()"
    >
      {{ scan.isLoading.value ? 'Scanning…' : 'Scan inbox' }}
    </button>
    <p role="status" class="muted">{{ scanned }}</p>
    <p v-if="scan.error.value" class="error" role="alert">
      {{ messageOf(scan.error.value) }}
    </p>
  </div>
  <TabsRoot :model-value="filter" @update:model-value="selectFilter">
    <TabsList class="tabs" aria-label="Status">
      <TabsTrigger v-for="value in FILTERS" :key="value" class="tab" :value="value">
        {{ filterLabel(value) }} ({{ counts.get(value) ?? 0 }})
      </TabsTrigger>
    </TabsList>
    <TabsContent v-for="value in FILTERS" :key="value" :value="value" class="tab-panel">
      <p v-if="entries.isLoading.value && !entries.data.value">
        Loading the intake queue…
      </p>
      <p v-else-if="entries.error.value" class="error" role="alert">
        The intake queue did not load: {{ messageOf(entries.error.value) }}
      </p>
      <p v-else-if="shown.length === 0" class="muted">No entries.</p>
      <ul v-else class="entries">
        <li v-for="entry in shown" :key="entry.id">
          <EntryCard :entry="entry" />
        </li>
      </ul>
    </TabsContent>
  </TabsRoot>
</template>

<style scoped>
.toolbar {
  margin-bottom: 1rem;
}

.toolbar p {
  margin: 0;
}

.entries {
  display: grid;
  gap: 0.75rem;
  margin: 0;
  padding: 0;
  list-style: none;
}
</style>
