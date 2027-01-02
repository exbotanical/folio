<script setup lang="ts">
import { computed } from 'vue'

import { roleLabel } from '../../../lib/catalogue/roles'
import { fieldsOf } from '../../../lib/fields/owners'
import { AUDIOBOOK, fieldRows } from '../../../lib/library/describe'
import CoverThumb from '../library/CoverThumb.vue'

import ItemCard from './ItemCard.vue'

import type { EditionPage, FieldEntry } from '../../../api/generated/types.gen'

const props = defineProps<{ edition: EditionPage; fieldEntries: readonly FieldEntry[] }>()

const title = computed(() =>
  [props.edition.title_proper, props.edition.subtitle].filter(Boolean).join(': '),
)
const publication = computed(() =>
  [props.edition.place, props.edition.publisher, props.edition.year]
    .filter(value => value != null && value !== '')
    .join(', '),
)
const series = computed(() =>
  props.edition.series_title
    ? [props.edition.series_title, props.edition.series_number].filter(Boolean).join(', ')
    : '',
)
const fields = computed(() =>
  fieldRows(fieldsOf(props.fieldEntries, 'edition'), props.edition.fields),
)
// An audiobook's cover is the picture that its audio files embed.
const covered = computed(
  () =>
    props.edition.cover_url != null ||
    props.edition.items.some(item => item.file?.format === AUDIOBOOK),
)
</script>

<template>
  <section
    class="panel edition"
    :aria-labelledby="`edition-${edition.id}-title`"
    data-test="edition"
  >
    <div class="head">
      <CoverThumb :edition="covered ? edition.id : null" :title="title" size="large" />
      <div>
        <h2 :id="`edition-${edition.id}-title`">{{ title }}</h2>
        <dl>
          <template v-if="publication">
            <dt>Publication</dt>
            <dd>{{ publication }}</dd>
          </template>
          <template v-if="edition.edition_statement">
            <dt>Edition</dt>
            <dd>{{ edition.edition_statement }}</dd>
          </template>
          <template v-if="edition.language">
            <dt>Language</dt>
            <dd>{{ edition.language }}</dd>
          </template>
          <dt>Translation</dt>
          <dd data-test="translation">
            {{ edition.is_translation ? 'Yes' : 'No' }}
            <span v-if="edition.translation_source === 'manual'" class="muted"
              >· set by hand</span
            >
          </dd>
          <template v-if="edition.translated_from">
            <dt>Translated from</dt>
            <dd>{{ edition.translated_from }}</dd>
          </template>
          <template v-if="edition.pages">
            <dt>Pages</dt>
            <dd>{{ edition.pages }}</dd>
          </template>
          <template
            v-for="person in edition.contributors"
            :key="`${person.agent}-${person.role}`"
          >
            <dt>{{ roleLabel(person.role) }}</dt>
            <dd>{{ person.display_name }}</dd>
          </template>
          <template v-if="series">
            <dt>Series</dt>
            <dd>{{ series }}</dd>
          </template>
          <template
            v-for="identifier in edition.identifiers ?? []"
            :key="`${identifier.scheme}-${identifier.value}`"
          >
            <dt>{{ identifier.scheme.toUpperCase() }}</dt>
            <dd>{{ identifier.value }}</dd>
          </template>
          <template v-if="edition.parts.length > 0">
            <dt>Parts</dt>
            <dd>
              {{
                edition.parts
                  .map(part => [part.designation, part.title].filter(Boolean).join(': '))
                  .join('; ')
              }}
            </dd>
          </template>
          <template v-for="field in fields" :key="field.name">
            <dt>{{ field.label }}</dt>
            <dd>{{ field.text }}</dd>
          </template>
        </dl>
      </div>
    </div>
    <p v-if="edition.items.length === 0" class="muted">The edition has no items.</p>
    <ItemCard
      v-for="item in edition.items"
      :key="item.id"
      :item="item"
      :field-entries="fieldEntries"
    />
  </section>
</template>

<style scoped>
.edition {
  margin-bottom: 1rem;
}

.head {
  display: flex;
  gap: 1rem;
  align-items: flex-start;
}

dl {
  display: grid;
  grid-template-columns: 9rem minmax(0, 1fr);
  gap: 2px 16px;
  margin: 0 0 8px;
}

dt {
  color: var(--text-2);
}

dd {
  margin: 0;
}
</style>
