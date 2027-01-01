<script setup lang="ts">
import { computed } from 'vue'

import TextField from '../../../components/common/TextField.vue'
import FieldList from '../../../components/fields/FieldList.vue'
import { fieldsOf } from '../../../lib/fields/owners'

import ContributorsEditor from './ContributorsEditor.vue'
import SchemeValueList from './SchemeValueList.vue'
import SubjectPicker from './SubjectPicker.vue'

import type {
  Classification,
  ClassificationScheme,
  FieldEntry,
  FormEntry,
  Identifier,
  IdentifierScheme,
  SubjectEntry,
  WorkType,
} from '../../../api/generated/types.gen'
import type { DraftForm } from './draft'

const props = defineProps<{
  fieldEntries: readonly FieldEntry[]
  subjects: readonly SubjectEntry[]
  forms: readonly FormEntry[]
}>()
const form = defineModel<DraftForm>({ required: true })

const WORK_TYPES: readonly { value: WorkType; label: string }[] = [
  { value: 'monograph', label: 'Monograph' },
  { value: 'serial', label: 'Serial' },
  { value: 'article', label: 'Article' },
  { value: 'anthology', label: 'Anthology' },
  { value: 'comic', label: 'Comic' },
  { value: 'audio', label: 'Audio' },
]

const IDENTIFIER_SCHEMES: readonly { scheme: IdentifierScheme; label: string }[] = [
  { scheme: 'isbn13', label: 'ISBN-13' },
  { scheme: 'isbn10', label: 'ISBN-10' },
  { scheme: 'lccn', label: 'LCCN' },
  { scheme: 'oclc', label: 'OCLC' },
  { scheme: 'olid', label: 'Open Library ID' },
  { scheme: 'doi', label: 'DOI' },
  { scheme: 'issn', label: 'ISSN' },
]

const CLASSIFICATION_SCHEMES: readonly { scheme: ClassificationScheme; label: string }[] =
  [
    { scheme: 'lcc', label: 'LCC' },
    { scheme: 'lcsh', label: 'LCSH' },
    { scheme: 'lcgft', label: 'LCGFT' },
    { scheme: 'ddc', label: 'DDC' },
    { scheme: 'wikidata_genre', label: 'Wikidata genre' },
  ]

const workFields = computed(() => fieldsOf(props.fieldEntries, 'work'))
const editionFields = computed(() => fieldsOf(props.fieldEntries, 'edition'))
const itemFields = computed(() =>
  fieldsOf(
    props.fieldEntries,
    form.value.draft.item.kind === 'physical' ? 'physical' : 'file',
  ),
)

function blankIdentifier(): Identifier {
  return { scheme: 'isbn13', value: '' }
}

function blankClassification(): Classification {
  return { scheme: 'lcc', value: '', source: null }
}

function setWorkType(event: Event): void {
  const value = event.target instanceof HTMLSelectElement ? event.target.value : ''
  const match = WORK_TYPES.find(type => type.value === value)
  if (match) {
    form.value.draft.work.work_type = match.value
  }
}

// A changed title or language makes the stored count stale, so the server counts it again.
function recountNonFiling(): void {
  form.value.nonFiling = ''
}

function setForm(event: Event): void {
  if (event.target instanceof HTMLSelectElement) {
    form.value.draft.work.form = event.target.value === '' ? null : event.target.value
  }
}
</script>

<template>
  <section class="panel" aria-labelledby="work-heading">
    <h2 id="work-heading">Work</h2>
    <div class="grid">
      <TextField
        id="work-title"
        v-model="form.draft.work.preferred_title"
        label="Preferred title"
        required
      />
      <TextField
        id="work-language"
        v-model="form.draft.work.original_language"
        label="Original language"
      />
      <TextField
        id="work-first-published"
        v-model="form.draft.work.first_published"
        label="First published"
      />
      <div class="field">
        <label for="work-type">Work type</label>
        <select id="work-type" :value="form.draft.work.work_type" @change="setWorkType">
          <option v-for="type in WORK_TYPES" :key="type.value" :value="type.value">
            {{ type.label }}
          </option>
        </select>
      </div>
      <div class="field">
        <label for="work-form">Form</label>
        <select id="work-form" :value="form.draft.work.form ?? ''" @change="setForm">
          <option value="">Chosen by the genre rules</option>
          <option v-for="entry in forms" :key="entry.key" :value="entry.key">
            {{ entry.label }}
          </option>
        </select>
      </div>
    </div>
    <ContributorsEditor
      v-model="form.workContributors"
      level="work"
      id-prefix="work-contributor"
    />
    <SubjectPicker v-model="form.subjects" :subjects="subjects" id-prefix="subject" />
    <FieldList
      v-if="workFields.length > 0"
      v-model="form.fields.work"
      :entries="workFields"
      id-prefix="work-field"
    />
  </section>

  <section class="panel" aria-labelledby="edition-heading">
    <h2 id="edition-heading">Edition</h2>
    <div class="grid">
      <TextField
        id="edition-title"
        v-model="form.draft.edition.title_proper"
        label="Title proper"
        required
        @update:model-value="recountNonFiling"
      />
      <TextField
        id="edition-non-filing"
        v-model="form.nonFiling"
        label="Non-filing characters, counted on save when empty"
        inputmode="numeric"
      />
      <TextField
        id="edition-subtitle"
        v-model="form.draft.edition.subtitle"
        label="Subtitle"
      />
      <TextField
        id="edition-language"
        v-model="form.draft.edition.language"
        label="Language"
        @update:model-value="recountNonFiling"
      />
      <TextField
        id="edition-translated-from"
        v-model="form.draft.edition.translated_from"
        label="Translated from"
      />
      <TextField
        id="edition-publisher"
        v-model="form.draft.edition.publisher"
        label="Publisher"
      />
      <TextField id="edition-place" v-model="form.draft.edition.place" label="Place" />
      <TextField id="edition-year" v-model="form.year" label="Year" inputmode="numeric" />
      <TextField
        id="edition-statement"
        v-model="form.draft.edition.edition_statement"
        label="Edition statement"
      />
      <TextField id="edition-series" v-model="form.seriesTitle" label="Series" />
      <TextField
        id="edition-series-number"
        v-model="form.seriesNumber"
        label="Number in series"
      />
      <TextField
        id="edition-part"
        v-model="form.partDesignation"
        label="Part, such as v. 1"
      />
      <TextField
        id="edition-part-title"
        v-model="form.partTitle"
        label="Title of the part"
      />
    </div>
    <ContributorsEditor
      v-model="form.editionContributors"
      level="edition"
      id-prefix="edition-contributor"
    />
    <SchemeValueList
      v-model="form.identifiers"
      legend="Identifiers"
      id-prefix="identifier"
      :schemes="IDENTIFIER_SCHEMES"
      :blank="blankIdentifier"
    />
    <SchemeValueList
      v-model="form.classifications"
      legend="Classifications"
      id-prefix="classification"
      :schemes="CLASSIFICATION_SCHEMES"
      :blank="blankClassification"
    />
    <FieldList
      v-if="editionFields.length > 0"
      v-model="form.fields.edition"
      :entries="editionFields"
      id-prefix="edition-field"
    />
  </section>

  <section class="panel" aria-labelledby="item-heading">
    <h2 id="item-heading">
      {{ form.draft.item.kind === 'physical' ? 'Physical copy' : 'File' }}
    </h2>
    <FieldList
      v-if="itemFields.length > 0"
      v-model="form.fields.item"
      :entries="itemFields"
      id-prefix="item-field"
    />
    <div class="field">
      <label for="item-notes">Notes</label>
      <textarea id="item-notes" v-model="form.draft.item.notes" rows="3"></textarea>
    </div>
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

fieldset {
  margin: 0 0 1rem;
  border: 1px solid var(--line);
  border-radius: 0.375rem;
}
</style>
