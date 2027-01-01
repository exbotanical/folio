<script setup lang="ts">
import { computed, ref, watch } from 'vue'

import { messageOf } from '../../../api/client'
import FieldEditor from '../../../components/fields/FieldEditor.vue'
import { fieldLabel } from '../../../lib/fields/values'
import {
  bulkChange,
  describeValue,
  emptyBulkForm,
  fieldChoice,
  nextMark,
} from '../../../lib/library/bulk'
import {
  useBulkApply,
  useBulkPreview,
  useBulkUndo,
  useLastBulkChange,
} from '../../queries/library'

import type {
  FieldEntry,
  FormEntry,
  LocationView,
  SubjectEntry,
  ValueChange,
} from '../../../api/generated/types.gen'
import type { RawField } from '../../../lib/fields/values'
import type { Mode, SubjectMark, ValueLabels } from '../../../lib/library/bulk'

const props = defineProps<{
  works: readonly number[]
  fieldEntries: readonly FieldEntry[]
  subjects: readonly SubjectEntry[]
  forms: readonly FormEntry[]
  locations: readonly LocationView[]
}>()

const MODES: readonly { value: Mode; label: string }[] = [
  { value: 'leave', label: 'Leave' },
  { value: 'set', label: 'Set' },
  { value: 'clear', label: 'Clear' },
]

const MARKS: Readonly<Record<SubjectMark, string>> = {
  leave: 'leave',
  add: 'add',
  remove: 'remove',
}

const form = ref(emptyBulkForm())
const attempted = ref(false)
const previewed = ref<null | { key: string; changes: ValueChange[] }>(null)
const notice = ref('')
const preview = useBulkPreview()
const apply = useBulkApply()
const undo = useBulkUndo()
const last = useLastBulkChange()

const fields = computed(() => props.fieldEntries.filter(entry => entry.enabled !== false))
const assembled = computed(() => bulkChange(props.works, form.value, fields.value))
const key = computed(() => JSON.stringify(assembled.value.change))
const current = computed(() =>
  previewed.value?.key === key.value ? previewed.value.changes : null,
)
const labels = computed<ValueLabels>(() => ({
  forms: new Map(props.forms.map(entry => [entry.key, entry.label])),
  subjects: new Map(props.subjects.map(entry => [entry.key, entry.label])),
  locations: new Map(props.locations.map(location => [location.id, location.name])),
}))
const busy = computed(
  () => preview.isLoading.value || apply.isLoading.value || undo.isLoading.value,
)
const error = computed(() => preview.error.value ?? apply.error.value ?? undo.error.value)

watch(
  () => props.works,
  () => {
    previewed.value = null
  },
)

function mode(event: Event): Mode {
  const value = event.target instanceof HTMLSelectElement ? event.target.value : ''
  return MODES.find(option => option.value === value)?.value ?? 'leave'
}

function valueOf(event: Event): string {
  return event.target instanceof HTMLSelectElement ? event.target.value : ''
}

function setFieldMode(name: string, event: Event): void {
  const choice = fieldChoice(form.value, name)
  form.value.fields = { ...form.value.fields, [name]: { ...choice, mode: mode(event) } }
}

function setFieldRaw(name: string, raw: RawField): void {
  const choice = fieldChoice(form.value, name)
  form.value.fields = { ...form.value.fields, [name]: { ...choice, raw } }
}

function cycle(subject: string): void {
  const mark = form.value.subjects[subject] ?? 'leave'
  form.value.subjects = { ...form.value.subjects, [subject]: nextMark(mark) }
}

function depth(subject: SubjectEntry): number {
  return subject.key.split('/').length - 1
}

async function runPreview(): Promise<void> {
  attempted.value = true
  notice.value = ''
  if (assembled.value.problems.length > 0) {
    return
  }
  const requested = key.value
  const changes = await preview.mutateAsync(assembled.value.change).catch(() => null)
  if (changes) {
    previewed.value = { key: requested, changes }
  }
}

async function runApply(): Promise<void> {
  if (!current.value) {
    return
  }
  const changes = await apply.mutateAsync(assembled.value.change).catch(() => null)
  if (changes) {
    previewed.value = null
    form.value = emptyBulkForm()
    attempted.value = false
    notice.value = `The change set ${String(changes.length)} values.`
  }
}

async function runUndo(): Promise<void> {
  notice.value = ''
  const undone = await undo.mutateAsync().catch(() => null)
  if (undone) {
    notice.value = `The undo restored ${String(undone.rows)} rows.`
  }
}
</script>

<template>
  <section class="panel bulk" aria-labelledby="bulk-heading" data-test="bulk">
    <div class="bulk-head">
      <h2 id="bulk-heading">Bulk edit of {{ works.length }} works</h2>
      <div class="actions">
        <button type="button" :disabled="busy" @click="runPreview">Preview</button>
        <button
          type="button"
          class="primary"
          :disabled="busy || !current"
          @click="runApply"
        >
          Apply
        </button>
        <button type="button" :disabled="busy || !last.data.value" @click="runUndo">
          Undo the last bulk change
        </button>
      </div>
    </div>
    <div
      v-if="attempted && assembled.problems.length > 0"
      role="alert"
      data-test="problems"
    >
      <ul class="error">
        <li v-for="problem in assembled.problems" :key="problem">{{ problem }}</li>
      </ul>
    </div>
    <p v-if="error" class="error" role="alert">{{ messageOf(error) }}</p>
    <p role="status">{{ notice }}</p>
    <table v-if="current" class="preview" data-test="preview">
      <caption>
        {{
          current.length === 0
            ? 'The change sets no value.'
            : `The change sets ${String(current.length)} values.`
        }}
      </caption>
      <thead>
        <tr>
          <th scope="col">Work</th>
          <th scope="col">Row</th>
          <th scope="col">Value</th>
          <th scope="col">Before</th>
          <th scope="col">After</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="(line, index) in current" :key="index">
          <td>{{ line.title }}</td>
          <td>{{ line.target }} {{ line.id }}</td>
          <td>{{ line.field }}</td>
          <td>{{ describeValue(line.field, line.before, labels) }}</td>
          <td>{{ describeValue(line.field, line.after, labels) }}</td>
        </tr>
      </tbody>
    </table>
    <div class="grid">
      <fieldset class="field">
        <legend>Form</legend>
        <label for="bulk-form-mode">Change</label>
        <select
          id="bulk-form-mode"
          :value="form.form.mode"
          @change="event => (form.form = { ...form.form, mode: mode(event) })"
        >
          <option v-for="option in MODES" :key="option.value" :value="option.value">
            {{ option.label }}
          </option>
        </select>
        <label v-if="form.form.mode === 'set'" for="bulk-form">Form to set</label>
        <select
          v-if="form.form.mode === 'set'"
          id="bulk-form"
          :value="form.form.key"
          @change="event => (form.form = { ...form.form, key: valueOf(event) })"
        >
          <option value="">Choose a form</option>
          <option v-for="entry in forms" :key="entry.key" :value="entry.key">
            {{ entry.label }}
          </option>
        </select>
      </fieldset>
      <fieldset class="field">
        <legend>Shelf location of the physical copies</legend>
        <label for="bulk-location-mode">Change</label>
        <select
          id="bulk-location-mode"
          :value="form.location.mode"
          @change="event => (form.location = { ...form.location, mode: mode(event) })"
        >
          <option v-for="option in MODES" :key="option.value" :value="option.value">
            {{ option.label }}
          </option>
        </select>
        <label v-if="form.location.mode === 'set'" for="bulk-location"
          >Location to set</label
        >
        <select
          v-if="form.location.mode === 'set'"
          id="bulk-location"
          :value="form.location.id"
          @change="event => (form.location = { ...form.location, id: valueOf(event) })"
        >
          <option value="">Choose a location</option>
          <option
            v-for="location in locations"
            :key="location.id"
            :value="String(location.id)"
          >
            {{ location.name }}
          </option>
        </select>
      </fieldset>
      <fieldset v-for="entry in fields" :key="entry.name" class="field">
        <legend>{{ fieldLabel(entry) }}</legend>
        <label :for="`bulk-field-${entry.name}-mode`">Change</label>
        <select
          :id="`bulk-field-${entry.name}-mode`"
          :value="fieldChoice(form, entry.name).mode"
          @change="event => setFieldMode(entry.name, event)"
        >
          <option v-for="option in MODES" :key="option.value" :value="option.value">
            {{ option.label }}
          </option>
        </select>
        <FieldEditor
          v-if="fieldChoice(form, entry.name).mode === 'set'"
          :id="`bulk-field-${entry.name}`"
          :entry="entry"
          :model-value="fieldChoice(form, entry.name).raw"
          @update:model-value="raw => setFieldRaw(entry.name, raw)"
        />
      </fieldset>
    </div>
    <fieldset class="subjects">
      <legend>Subjects: each press cycles leave, add, and remove</legend>
      <ul>
        <li
          v-for="subject in subjects"
          :key="subject.key"
          :style="{ paddingInlineStart: `${depth(subject) * 1.25}rem` }"
        >
          <button
            type="button"
            class="mark"
            :data-mark="form.subjects[subject.key] ?? 'leave'"
            :aria-label="`${subject.label}: ${MARKS[form.subjects[subject.key] ?? 'leave']}`"
            @click="cycle(subject.key)"
          >
            <span aria-hidden="true" class="glyph">{{
              { leave: '·', add: '+', remove: '−' }[form.subjects[subject.key] ?? 'leave']
            }}</span>
            {{ subject.label }}
          </button>
        </li>
      </ul>
    </fieldset>
  </section>
</template>

<style scoped>
.bulk {
  margin-bottom: 1rem;
}

.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(100%, 14rem), 1fr));
  gap: 0 1rem;
}

.subjects ul {
  columns: 16rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.subjects li {
  break-inside: avoid;
}

.mark {
  min-height: 2rem;
  margin: 0.1rem 0;
  border: 0;
  background: none;
  text-align: start;
}

.mark[data-mark='add'],
.mark[data-mark='remove'] {
  font-weight: 700;
}

.glyph {
  display: inline-block;
  width: 1rem;
}

/* The count and the actions come first, with the preview and the messages below them, so
   that the panel's buttons are in view beside the rows and nothing above a result moves. */
.bulk-head {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 16px;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 12px;
}

.bulk-head h2 {
  margin: 0;
}

.preview {
  margin-bottom: 16px;
}
</style>
