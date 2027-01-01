<script setup lang="ts">
import { computed } from 'vue'

import TextField from '../../../components/common/TextField.vue'
import FieldList from '../../../components/fields/FieldList.vue'
import { fieldsOf } from '../../../lib/fields/owners'

import ContributorsEditor from './ContributorsEditor.vue'
import SubjectPicker from './SubjectPicker.vue'

import type {
  FieldEntry,
  FormEntry,
  SubjectEntry,
  WorkType,
} from '../../../api/generated/types.gen'
import type { WorkForm } from './draft'

const props = defineProps<{
  fieldEntries: readonly FieldEntry[]
  subjects: readonly SubjectEntry[]
  forms: readonly FormEntry[]
}>()
const form = defineModel<WorkForm>({ required: true })

const WORK_TYPES: readonly { value: WorkType; label: string }[] = [
  { value: 'monograph', label: 'Monograph' },
  { value: 'serial', label: 'Serial' },
  { value: 'article', label: 'Article' },
  { value: 'anthology', label: 'Anthology' },
  { value: 'comic', label: 'Comic' },
  { value: 'audio', label: 'Audio' },
]

const workFields = computed(() => fieldsOf(props.fieldEntries, 'work'))

function setWorkType(event: Event): void {
  const value = event.target instanceof HTMLSelectElement ? event.target.value : ''
  const match = WORK_TYPES.find(type => type.value === value)
  if (match) {
    form.value.draft.work_type = match.value
  }
}

function setForm(event: Event): void {
  if (event.target instanceof HTMLSelectElement) {
    form.value.draft.form = event.target.value === '' ? null : event.target.value
  }
}
</script>

<template>
  <section class="panel" aria-labelledby="work-heading">
    <h2 id="work-heading">Work</h2>
    <div class="grid">
      <TextField
        id="work-title"
        v-model="form.draft.preferred_title"
        label="Preferred title"
        required
      />
      <TextField
        id="work-language"
        v-model="form.draft.original_language"
        label="Original language"
      />
      <TextField
        id="work-first-published"
        v-model="form.draft.first_published"
        label="First published"
      />
      <div class="field">
        <label for="work-type">Work type</label>
        <select id="work-type" :value="form.draft.work_type" @change="setWorkType">
          <option v-for="type in WORK_TYPES" :key="type.value" :value="type.value">
            {{ type.label }}
          </option>
        </select>
      </div>
      <div class="field">
        <label for="work-form">Form</label>
        <select id="work-form" :value="form.draft.form ?? ''" @change="setForm">
          <option value="">Chosen by the genre rules</option>
          <option v-for="entry in forms" :key="entry.key" :value="entry.key">
            {{ entry.label }}
          </option>
        </select>
      </div>
    </div>
    <ContributorsEditor
      v-model="form.contributors"
      level="work"
      id-prefix="work-contributor"
    />
    <SubjectPicker v-model="form.subjects" :subjects="subjects" id-prefix="subject" />
    <FieldList
      v-if="workFields.length > 0"
      v-model="form.fields"
      :entries="workFields"
      id-prefix="work-field"
    />
  </section>
</template>

<style scoped>
section {
  margin-bottom: 1rem;
}

.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(16rem, 1fr));
  gap: 0 1rem;
}
</style>
