<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { RouterLink, useRoute } from 'vue-router'

import { messageOf } from '../../api/client'
import { roleLabel } from '../../lib/catalogue/roles'
import { fieldsOf } from '../../lib/fields/owners'
import { fieldRows } from '../../lib/library/describe'
import EditionEditor from '../components/review/EditionEditor.vue'
import ItemEditor from '../components/review/ItemEditor.vue'
import WorkEditor from '../components/review/WorkEditor.vue'
import EditionDetails from '../components/work/EditionDetails.vue'
import ReadingPanel from '../components/work/ReadingPanel.vue'
import { assembleRevision, revisionForm } from '../components/work/revision'
import { useLoadRevision, useSaveRevision, useWorkPage } from '../queries/library'
import { useFieldSettings, useFormSettings, useGenreSettings } from '../queries/settings'

import type { RevisionForm } from '../components/work/revision'

const props = defineProps<{ id: number }>()
const route = useRoute()

const page = useWorkPage(() => props.id)
const fieldSettings = useFieldSettings()
const genreSettings = useGenreSettings()
const formSettings = useFormSettings()
const load = useLoadRevision()
const save = useSaveRevision()

const form = ref<null | RevisionForm>(null)
const attempted = ref(false)

const work = computed(() => page.data.value)
const fieldEntries = computed(() => fieldSettings.data.value ?? [])
const forms = computed(() => formSettings.data.value?.vocabulary ?? [])
const formKeys = computed(() => forms.value.map(entry => entry.key))
const subjects = computed(() => genreSettings.data.value?.subjects ?? [])
const formLabel = computed(() => {
  const key = work.value?.form?.key
  return key ? (forms.value.find(entry => entry.key === key)?.label ?? key) : null
})
const workFields = computed(() =>
  fieldRows(fieldsOf(fieldEntries.value, 'work'), work.value?.fields),
)
const assembled = computed(() =>
  form.value ? assembleRevision(form.value, fieldEntries.value, formKeys.value) : null,
)
const problems = computed(() => assembled.value?.problems ?? [])
const busy = computed(() => load.isLoading.value || save.isLoading.value)

watch(
  () => props.id,
  () => {
    form.value = null
  },
)

// A link with `?edit=1`, such as that of an entry filed without review, opens the editor once
// the work and its fields have loaded.
watch(
  [() => work.value?.id, () => fieldSettings.data.value],
  async ([loaded, entries]) => {
    if (loaded !== undefined && entries && route.query.edit === '1' && !form.value) {
      await edit()
    }
  },
  { immediate: true },
)

async function edit(): Promise<void> {
  attempted.value = false
  const revision = await load.mutateAsync(props.id).catch(() => null)
  form.value = revision ? revisionForm(revision, fieldEntries.value) : null
}

async function submit(): Promise<void> {
  attempted.value = true
  if (!assembled.value || problems.value.length > 0) {
    return
  }
  const saved = await save
    .mutateAsync({ id: props.id, revision: assembled.value.revision })
    .catch(() => null)
  if (saved) {
    form.value = null
  }
}

function cancel(): void {
  form.value = null
  save.reset()
}
</script>

<template>
  <h1 tabindex="-1">{{ work?.preferred_title ?? 'Work' }}</h1>
  <p><RouterLink to="/library">Back to the library</RouterLink></p>
  <p v-if="page.error.value" class="error" role="alert">
    The work did not load: {{ messageOf(page.error.value) }}
  </p>
  <p v-else-if="!work">Loading the work…</p>
  <form v-else-if="form" novalidate @submit.prevent="submit">
    <WorkEditor
      v-model="form.work"
      :field-entries="fieldEntries"
      :subjects="subjects"
      :forms="forms"
    />
    <template v-for="edition in form.editions" :key="edition.id">
      <EditionEditor
        v-model="edition.form"
        :field-entries="fieldEntries"
        :id-prefix="`edition-${String(edition.id)}`"
        :heading="edition.heading"
        :with-part="false"
      />
      <ItemEditor
        v-for="item in edition.items"
        :key="item.id"
        v-model="item.form"
        :field-entries="fieldEntries"
        :id-prefix="`item-${item.id}`"
        :heading="item.heading"
      />
    </template>
    <div
      v-if="attempted && problems.length > 0"
      class="panel"
      role="alert"
      data-test="problems"
    >
      <h2>The work cannot be saved</h2>
      <ul class="error">
        <li v-for="problem in problems" :key="problem">{{ problem }}</li>
      </ul>
    </div>
    <p v-if="save.error.value" class="error" role="alert">
      {{ messageOf(save.error.value) }}
    </p>
    <div class="actions">
      <button type="submit" class="primary" :disabled="busy">Save</button>
      <button type="button" :disabled="busy" @click="cancel">Cancel</button>
    </div>
  </form>
  <template v-else>
    <section class="panel work" aria-labelledby="work-heading">
      <div class="heading">
        <h2 id="work-heading">Work</h2>
        <button type="button" :disabled="busy" @click="edit">Edit</button>
      </div>
      <p v-if="load.error.value" class="error" role="alert">
        The editor did not load: {{ messageOf(load.error.value) }}
      </p>
      <dl>
        <dt>Preferred title</dt>
        <dd>{{ work.preferred_title }}</dd>
        <template v-if="work.original_language">
          <dt>Original language</dt>
          <dd>{{ work.original_language }}</dd>
        </template>
        <template
          v-for="person in work.contributors"
          :key="`${person.agent}-${person.role}`"
        >
          <dt>{{ roleLabel(person.role) }}</dt>
          <dd>{{ person.display_name }}</dd>
        </template>
        <dt>Subjects</dt>
        <dd>
          {{
            work.subjects.length === 0
              ? 'None'
              : work.subjects.map(subject => subject.label).join(', ')
          }}
        </dd>
        <dt>Form</dt>
        <dd>
          {{ formLabel ?? 'None' }}
          <span v-if="work.form" class="muted">
            ({{
              work.form.source === 'manual'
                ? 'chosen by hand'
                : 'chosen by the genre rules'
            }})
          </span>
        </dd>
        <template v-if="work.first_published">
          <dt>First published</dt>
          <dd>{{ work.first_published }}</dd>
        </template>
        <template v-if="work.notes">
          <dt>Notes</dt>
          <dd>{{ work.notes }}</dd>
        </template>
        <template v-for="field in workFields" :key="field.name">
          <dt>{{ field.label }}</dt>
          <dd>{{ field.text }}</dd>
        </template>
      </dl>
    </section>
    <ReadingPanel :work="work" />
    <p v-if="work.editions.length === 0" class="muted">The work has no editions.</p>
    <EditionDetails
      v-for="edition in work.editions"
      :key="edition.id"
      :edition="edition"
      :field-entries="fieldEntries"
    />
  </template>
</template>

<style scoped>
.work {
  margin-bottom: 1rem;
}

.heading {
  display: flex;
  gap: 1rem;
  align-items: baseline;
  justify-content: space-between;
}

dl {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 0.25rem 1rem;
  margin: 0;
}

dt {
  color: var(--text-2);
}

dd {
  margin: 0;
}

form .actions {
  margin-top: 1rem;
}
</style>
