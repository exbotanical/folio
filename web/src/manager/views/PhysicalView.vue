<script setup lang="ts">
import { computed, ref, useTemplateRef } from 'vue'
import { RouterLink, useRouter } from 'vue-router'

import { messageOf } from '../../api/client'
import FieldList from '../../components/fields/FieldList.vue'
import { fieldsOf } from '../../lib/fields/owners'
import { collectValues } from '../../lib/fields/values'
import { normalizeIsbn } from '../../lib/isbn/isbn'
import { useAddPhysical } from '../queries/intake'
import { useFieldSettings } from '../queries/settings'

import type { IntakeEntryView } from '../../api/generated/types.gen'
import type { RawField } from '../../lib/fields/values'

const router = useRouter()
const fieldSettings = useFieldSettings()
const add = useAddPhysical()

const isbnInput = useTemplateRef<HTMLInputElement>('isbn-input')
const isbn = ref('')
const notes = ref('')
const raws = ref<Record<string, RawField>>({})
const problem = ref<null | string>(null)
const recorded = ref<IntakeEntryView | null>(null)

const copyFields = computed(() => fieldsOf(fieldSettings.data.value ?? [], 'physical'))

// A barcode scanner types the digits and then Enter, which submits the form.
async function submit(): Promise<void> {
  recorded.value = null
  const normalized = normalizeIsbn(isbn.value)
  const collected = collectValues(copyFields.value, raws.value)
  problem.value =
    normalized === null
      ? 'Enter a valid ISBN-10 or ISBN-13.'
      : Object.keys(collected.problems).length > 0
        ? 'Correct the copy fields marked below.'
        : null
  if (normalized === null || problem.value !== null) {
    isbnInput.value?.focus()
    return
  }
  const trimmedNotes = notes.value.trim()
  const entry = await add
    .mutateAsync({
      isbn: normalized,
      fields: collected.values,
      notes: trimmedNotes === '' ? null : trimmedNotes,
    })
    .catch(() => null)
  if (!entry) {
    return
  }
  if (entry.proposal) {
    await router.push(`/intake/${String(entry.id)}`)
    return
  }
  showRecorded(entry)
}

// Shows the entry that no source identified and readies the form for the next ISBN.
function showRecorded(entry: IntakeEntryView): void {
  recorded.value = entry
  isbn.value = ''
  isbnInput.value?.focus()
}
</script>

<template>
  <h1 tabindex="-1">Add physical item</h1>
  <p class="muted">
    Type the ISBN or scan its barcode. The item is identified and its review opens.
  </p>
  <form class="panel" novalidate @submit.prevent="submit">
    <div class="field isbn">
      <label for="physical-isbn">ISBN</label>
      <input
        id="physical-isbn"
        ref="isbn-input"
        v-model="isbn"
        type="text"
        inputmode="numeric"
        autocomplete="off"
        autofocus
        :aria-invalid="problem && !normalizeIsbn(isbn) ? 'true' : undefined"
        aria-describedby="physical-problem"
      />
    </div>
    <FieldList
      v-if="copyFields.length > 0"
      v-model="raws"
      :entries="copyFields"
      id-prefix="physical-field"
    />
    <div class="field">
      <label for="physical-notes">Notes</label>
      <textarea id="physical-notes" v-model="notes" rows="2"></textarea>
    </div>
    <p id="physical-problem" class="problem" :hidden="!problem">{{ problem }}</p>
    <p v-if="add.error.value" class="error" role="alert">
      {{ messageOf(add.error.value) }}
    </p>
    <div class="actions">
      <button type="submit" class="primary" :disabled="add.isLoading.value">
        {{ add.isLoading.value ? 'Identifying…' : 'Add' }}
      </button>
    </div>
  </form>
  <p v-if="recorded" role="status" class="notice" data-test="recorded">
    The queue records entry {{ recorded.id }}, which no source identified<template
      v-if="recorded.error"
      >: {{ recorded.error }}</template
    >.
    <RouterLink :to="`/intake/${recorded.id}`">Open entry {{ recorded.id }}</RouterLink>
  </p>
</template>

<style scoped>
.isbn input {
  max-width: 20rem;
  font-size: 1.25rem;
}
</style>
