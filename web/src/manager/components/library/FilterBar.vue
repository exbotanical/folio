<script setup lang="ts">
import { computed } from 'vue'

import { valueLabel } from '../../../lib/fields/values'
import { READING_STATUSES } from '../../../lib/library/describe'
import { HOLDINGS } from '../../../lib/library/shelf'

import type {
  FieldEntry,
  FormEntry,
  LocationView,
  SubjectEntry,
} from '../../../api/generated/types.gen'
import type { Filters } from '../../../lib/library/shelf'

const props = defineProps<{
  filters: Filters
  subjects: readonly SubjectEntry[]
  forms: readonly FormEntry[]
  locations: readonly LocationView[]
  fieldEntries: readonly FieldEntry[]
}>()
const emit = defineEmits<{ update: [filters: Filters] }>()

type TextKey = 'condition' | 'contributor' | 'form' | 'language' | 'subject'
type NumberKey = 'location' | 'year_from' | 'year_to'

// The values of the condition copy field, when it is configured and enabled.
const conditions = computed(
  () =>
    props.fieldEntries.find(
      entry =>
        entry.name === 'condition' && entry.enabled !== false && entry.type === 'enum',
    )?.values ?? [],
)

/** The locations in tree order, each with its depth. */
const shelves = computed(() => {
  const ordered: { id: number; name: string; depth: number }[] = []
  const visit = (parent: null | number, depth: number): void => {
    for (const location of props.locations.filter(
      candidate => (candidate.parent ?? null) === parent,
    )) {
      ordered.push({ id: location.id, name: location.name, depth })
      visit(location.id, depth + 1)
    }
  }
  visit(null, 0)
  return ordered
})

function depthOf(key: string): number {
  return key.split('/').length - 1
}

function indent(depth: number): string {
  return '\u{A0}\u{A0}'.repeat(depth)
}

function valueOf(event: Event): string {
  return event.target instanceof HTMLInputElement ||
    event.target instanceof HTMLSelectElement
    ? event.target.value.trim()
    : ''
}

function change(next: Filters): void {
  emit(
    'update',
    Object.fromEntries(Object.entries(next).filter(([, value]) => value !== undefined)),
  )
}

function setText(key: TextKey, event: Event): void {
  const value = valueOf(event)
  change({ ...props.filters, [key]: value === '' ? undefined : value })
}

function setNumber(key: NumberKey, event: Event): void {
  const value = valueOf(event)
  change({
    ...props.filters,
    [key]: /^-?\d+$/.test(value) ? Number(value) : undefined,
  })
}

function setHolding(event: Event): void {
  const value = valueOf(event)
  change({
    ...props.filters,
    holding: HOLDINGS.find(option => option.value === value)?.value,
  })
}

function setReading(event: Event): void {
  const value = valueOf(event)
  change({
    ...props.filters,
    reading: READING_STATUSES.find(option => option.value === value)?.value,
  })
}

function setFormEvidence(event: Event): void {
  const value = valueOf(event)
  change({
    ...props.filters,
    form_unverified: value === '' ? undefined : value === 'true',
  })
}

function setLoan(event: Event): void {
  const value = valueOf(event)
  change({ ...props.filters, on_loan: value === '' ? undefined : value === 'true' })
}
</script>

<template>
  <fieldset class="filters" data-test="filters">
    <legend>Filters</legend>
    <div class="field">
      <label for="filter-subject">Subject</label>
      <select
        id="filter-subject"
        :value="filters.subject ?? ''"
        @change="event => setText('subject', event)"
      >
        <option value="">Any</option>
        <option v-for="subject in subjects" :key="subject.key" :value="subject.key">
          {{ indent(depthOf(subject.key)) }}{{ subject.label }}
        </option>
      </select>
    </div>
    <div class="field">
      <label for="filter-form">Form</label>
      <select
        id="filter-form"
        :value="filters.form ?? ''"
        @change="event => setText('form', event)"
      >
        <option value="">Any</option>
        <option v-for="entry in forms" :key="entry.key" :value="entry.key">
          {{ entry.label }}
        </option>
      </select>
    </div>
    <div class="field">
      <label for="filter-form-evidence">Form evidence</label>
      <select
        id="filter-form-evidence"
        :value="
          filters.form_unverified === undefined ? '' : String(filters.form_unverified)
        "
        @change="setFormEvidence"
      >
        <option value="">Any</option>
        <option value="true">Form unverified</option>
        <option value="false">Verified or chosen by hand</option>
      </select>
    </div>
    <div class="field">
      <label for="filter-contributor">Author or contributor</label>
      <input
        id="filter-contributor"
        type="text"
        autocomplete="off"
        :value="filters.contributor ?? ''"
        @change="event => setText('contributor', event)"
      />
    </div>
    <div class="field">
      <label for="filter-language">Language code</label>
      <input
        id="filter-language"
        type="text"
        autocomplete="off"
        :value="filters.language ?? ''"
        @change="event => setText('language', event)"
      />
    </div>
    <div class="field">
      <label for="filter-year-from">Published from</label>
      <input
        id="filter-year-from"
        type="text"
        inputmode="numeric"
        autocomplete="off"
        :value="filters.year_from ?? ''"
        @change="event => setNumber('year_from', event)"
      />
    </div>
    <div class="field">
      <label for="filter-year-to">Published to</label>
      <input
        id="filter-year-to"
        type="text"
        inputmode="numeric"
        autocomplete="off"
        :value="filters.year_to ?? ''"
        @change="event => setNumber('year_to', event)"
      />
    </div>
    <div class="field">
      <label for="filter-holding">Format and copy</label>
      <select id="filter-holding" :value="filters.holding ?? ''" @change="setHolding">
        <option value="">Any</option>
        <option v-for="option in HOLDINGS" :key="option.value" :value="option.value">
          {{ option.label }}
        </option>
      </select>
    </div>
    <div class="field">
      <label for="filter-location">Shelf location</label>
      <select
        id="filter-location"
        :value="filters.location ?? ''"
        @change="event => setNumber('location', event)"
      >
        <option value="">Any</option>
        <option v-for="shelf in shelves" :key="shelf.id" :value="shelf.id">
          {{ indent(shelf.depth) }}{{ shelf.name }}
        </option>
      </select>
    </div>
    <div v-if="conditions.length > 0" class="field">
      <label for="filter-condition">Condition</label>
      <select
        id="filter-condition"
        :value="filters.condition ?? ''"
        @change="event => setText('condition', event)"
      >
        <option value="">Any</option>
        <option v-for="value in conditions" :key="value" :value="value">
          {{ valueLabel(value) }}
        </option>
      </select>
    </div>
    <div class="field">
      <label for="filter-loan">On loan</label>
      <select
        id="filter-loan"
        :value="filters.on_loan === undefined ? '' : String(filters.on_loan)"
        @change="setLoan"
      >
        <option value="">Either</option>
        <option value="true">On loan</option>
        <option value="false">Not on loan</option>
      </select>
    </div>
    <div class="field">
      <label for="filter-reading">Reading status</label>
      <select id="filter-reading" :value="filters.reading ?? ''" @change="setReading">
        <option value="">Any</option>
        <option
          v-for="option in READING_STATUSES"
          :key="option.value"
          :value="option.value"
        >
          {{ option.label }}
        </option>
      </select>
    </div>
    <div class="clear">
      <button
        type="button"
        :disabled="Object.keys(filters).length === 0"
        @click="change({})"
      >
        Clear filters
      </button>
    </div>
  </fieldset>
</template>

<style scoped>
.filters {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(100%, 11rem), 1fr));
  gap: 0 0.75rem;
  margin: 0 0 1rem;
  padding: 0.75rem;
  border: 1px solid var(--line);
  border-radius: 0.5rem;
}

.clear {
  display: flex;
  align-items: end;
  margin-bottom: 0.75rem;
}
</style>
