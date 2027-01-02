<script setup lang="ts">
import { computed } from 'vue'

import { useChange } from '../../../components/common/changes'
import TextField from '../../../components/common/TextField.vue'
import FieldList from '../../../components/fields/FieldList.vue'
import { fieldsOf } from '../../../lib/fields/owners'

import ContributorsEditor from './ContributorsEditor.vue'
import SchemeValueList from './SchemeValueList.vue'

import type {
  Classification,
  ClassificationScheme,
  FieldEntry,
  Identifier,
  IdentifierScheme,
} from '../../../api/generated/types.gen'
import type { EditionForm } from './draft'

const props = withDefaults(
  defineProps<{
    fieldEntries: readonly FieldEntry[]
    /** The prefix of each control's id, unique on the page. */
    idPrefix?: string
    heading?: string
    /** Whether the editor edits the volume or issue that the item carries. */
    withPart?: boolean
  }>(),
  { idPrefix: 'edition', heading: 'Edition', withPart: true },
)
const form = defineModel<EditionForm>({ required: true })

const IDENTIFIER_SCHEMES: readonly { scheme: IdentifierScheme; label: string }[] = [
  { scheme: 'isbn13', label: 'ISBN-13' },
  { scheme: 'isbn10', label: 'ISBN-10' },
  { scheme: 'lccn', label: 'LCCN' },
  { scheme: 'oclc', label: 'OCLC' },
  { scheme: 'olid', label: 'Open Library ID' },
  { scheme: 'doi', label: 'DOI' },
  { scheme: 'issn', label: 'ISSN' },
  { scheme: 'asin', label: 'ASIN' },
]

const CLASSIFICATION_SCHEMES: readonly { scheme: ClassificationScheme; label: string }[] =
  [
    { scheme: 'lcc', label: 'LCC' },
    { scheme: 'lcsh', label: 'LCSH' },
    { scheme: 'lcgft', label: 'LCGFT' },
    { scheme: 'ddc', label: 'DDC' },
    { scheme: 'wikidata_genre', label: 'Wikidata genre' },
    { scheme: 'wikidata_subject', label: 'Wikidata main subject' },
  ]

const TRANSLATION: readonly { value: string; label: string }[] = [
  { value: '', label: 'Decided by the rule' },
  { value: 'yes', label: 'A translation' },
  { value: 'no', label: 'Not a translation' },
]

const editionFields = computed(() => fieldsOf(props.fieldEntries, 'edition'))
const id = (name: string) => `${props.idPrefix}-${name}`
const translation = useChange(() => 'edition.is_translation')
const translationValue = computed(() => {
  const chosen = form.value.draft.is_translation
  if (chosen == null) {
    return ''
  }
  return chosen ? 'yes' : 'no'
})

function setTranslation(event: Event): void {
  if (event.target instanceof HTMLSelectElement) {
    const { value } = event.target
    form.value.draft.is_translation = value === '' ? null : value === 'yes'
    translation.edited()
  }
}

function blankIdentifier(): Identifier {
  return { scheme: 'isbn13', value: '' }
}

function blankClassification(): Classification {
  return { scheme: 'lcc', value: '', source: null }
}

// A changed title or language makes the stored count stale, so the server counts it again.
function recountNonFiling(): void {
  form.value.nonFiling = ''
}
</script>

<template>
  <section class="panel" :aria-labelledby="id('heading')">
    <h2 :id="id('heading')">{{ heading }}</h2>
    <div class="grid">
      <TextField
        :id="id('title')"
        v-model="form.draft.title_proper"
        change="edition.title_proper"
        label="Title proper"
        required
        @update:model-value="recountNonFiling"
      />
      <TextField
        :id="id('non-filing')"
        v-model="form.nonFiling"
        change="edition.non_filing"
        label="Non-filing characters, counted on save when empty"
        inputmode="numeric"
      />
      <TextField
        :id="id('subtitle')"
        v-model="form.draft.subtitle"
        change="edition.subtitle"
        label="Subtitle"
      />
      <TextField
        :id="id('language')"
        v-model="form.draft.language"
        change="edition.language"
        label="Language"
        @update:model-value="recountNonFiling"
      />
      <TextField
        :id="id('translated-from')"
        v-model="form.draft.translated_from"
        change="edition.translated_from"
        label="Translated from"
      />
      <div class="field" :data-changed="translation.changed.value ? '' : undefined">
        <label :for="id('translation')"
          >Translation<span v-if="translation.changed.value" class="changed-mark">
            · changed</span
          ></label
        >
        <select
          :id="id('translation')"
          :value="translationValue"
          @change="setTranslation"
        >
          <option v-for="option in TRANSLATION" :key="option.value" :value="option.value">
            {{ option.label }}
          </option>
        </select>
      </div>
      <TextField
        :id="id('publisher')"
        v-model="form.draft.publisher"
        change="edition.publisher"
        label="Publisher"
      />
      <TextField
        :id="id('place')"
        v-model="form.draft.place"
        change="edition.place"
        label="Place"
      />
      <TextField
        :id="id('year')"
        v-model="form.year"
        change="edition.year"
        label="Year"
        inputmode="numeric"
      />
      <TextField
        :id="id('pages')"
        v-model="form.pages"
        change="edition.pages"
        label="Pages"
        inputmode="numeric"
      />
      <TextField
        :id="id('statement')"
        v-model="form.draft.edition_statement"
        change="edition.edition_statement"
        label="Edition statement"
      />
      <TextField
        :id="id('series')"
        v-model="form.seriesTitle"
        change="edition.series"
        label="Series"
      />
      <TextField
        :id="id('series-number')"
        v-model="form.seriesNumber"
        change="edition.series_number"
        label="Number in series"
      />
      <template v-if="withPart">
        <TextField
          :id="id('part')"
          v-model="form.partDesignation"
          change="edition.part"
          label="Part, such as v. 1"
        />
        <TextField
          :id="id('part-title')"
          v-model="form.partTitle"
          change="edition.part_title"
          label="Title of the part"
        />
      </template>
    </div>
    <ContributorsEditor
      v-model="form.contributors"
      level="edition"
      :id-prefix="id('contributor')"
      change="edition.contributors"
    />
    <SchemeValueList
      v-model="form.identifiers"
      legend="Identifiers"
      :id-prefix="id('identifier')"
      change="edition.identifiers"
      :schemes="IDENTIFIER_SCHEMES"
      :blank="blankIdentifier"
    />
    <SchemeValueList
      v-model="form.classifications"
      legend="Classifications"
      :id-prefix="id('classification')"
      change="edition.classifications"
      :schemes="CLASSIFICATION_SCHEMES"
      :blank="blankClassification"
    />
    <FieldList
      v-if="editionFields.length > 0"
      v-model="form.fields"
      :entries="editionFields"
      :id-prefix="id('field')"
      change="edition.fields"
    />
  </section>
</template>

<style scoped>
section {
  margin-bottom: 1rem;
}

.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(100%, 16rem), 1fr));
  gap: 0 1rem;
}
</style>
