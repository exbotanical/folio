<script setup lang="ts">
import { computed, ref, watch } from 'vue'

import { messageOf } from '../../../api/client'
import { READING_STATUSES, readingOf } from '../../../lib/library/describe'
import { useSetReading } from '../../queries/library'

import type { ReadingStatus, WorkView } from '../../../api/generated/types.gen'

const props = defineProps<{ work: WorkView }>()

const save = useSetReading()
const status = ref<'' | ReadingStatus>('')
const started = ref('')
const finished = ref('')
const attempted = ref(false)
const saved = ref(false)

const checked = computed(() => readingOf(status.value, started.value, finished.value))

watch(
  () => props.work.reading,
  reading => {
    status.value = reading?.status ?? ''
    started.value = reading?.started ?? ''
    finished.value = reading?.finished ?? ''
  },
  { immediate: true },
)

function setStatus(event: Event): void {
  const value = event.target instanceof HTMLSelectElement ? event.target.value : ''
  status.value = READING_STATUSES.find(option => option.value === value)?.value ?? ''
  saved.value = false
}

async function submit(): Promise<void> {
  attempted.value = true
  saved.value = false
  if (checked.value.problems.length > 0) {
    return
  }
  const result = await save
    .mutateAsync({ work: props.work, reading: checked.value.reading })
    .catch(() => null)
  saved.value = result !== null
}
</script>

<template>
  <section class="panel" aria-labelledby="reading-heading">
    <h2 id="reading-heading">Reading</h2>
    <form class="reading" novalidate @submit.prevent="submit">
      <div class="field">
        <label for="reading-status">Status</label>
        <select id="reading-status" :value="status" @change="setStatus">
          <option value="">No status</option>
          <option
            v-for="option in READING_STATUSES"
            :key="option.value"
            :value="option.value"
          >
            {{ option.label }}
          </option>
        </select>
      </div>
      <div class="field">
        <label for="reading-started">Started, YYYY-MM-DD</label>
        <input
          id="reading-started"
          v-model="started"
          type="text"
          inputmode="numeric"
          autocomplete="off"
        />
      </div>
      <div class="field">
        <label for="reading-finished">Finished, YYYY-MM-DD</label>
        <input
          id="reading-finished"
          v-model="finished"
          type="text"
          inputmode="numeric"
          autocomplete="off"
        />
      </div>
      <div class="actions">
        <button type="submit" :disabled="save.isLoading.value">Save reading</button>
      </div>
    </form>
    <div v-if="attempted && checked.problems.length > 0" role="alert">
      <ul class="error">
        <li v-for="problem in checked.problems" :key="problem">{{ problem }}</li>
      </ul>
    </div>
    <p v-if="save.error.value" class="error" role="alert">
      {{ messageOf(save.error.value) }}
    </p>
    <p v-if="saved" role="status">The reading status is saved.</p>
  </section>
</template>

<style scoped>
.reading {
  display: flex;
  flex-wrap: wrap;
  gap: 0 1rem;
  align-items: end;
}

.reading .actions {
  margin-bottom: 0.75rem;
}
</style>
