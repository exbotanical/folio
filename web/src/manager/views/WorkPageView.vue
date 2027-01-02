<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { RouterLink, useRoute, useRouter } from 'vue-router'

import { messageOf } from '../../api/client'
import { evidenceText, formReason, isUnverified } from '../../lib/catalogue/evidence'
import { roleLabel } from '../../lib/catalogue/roles'
import { workTypeLabel } from '../../lib/catalogue/types'
import { fieldsOf } from '../../lib/fields/owners'
import { fieldRows } from '../../lib/library/describe'
import EditionEditor from '../components/review/EditionEditor.vue'
import ItemEditor from '../components/review/ItemEditor.vue'
import WorkEditor from '../components/review/WorkEditor.vue'
import DeleteDialog from '../components/work/DeleteDialog.vue'
import EditionDetails from '../components/work/EditionDetails.vue'
import ReadingPanel from '../components/work/ReadingPanel.vue'
import { assembleRevision, revisionForm } from '../components/work/revision'
import {
  useDeleteWork,
  useLoadRevision,
  useSaveRevision,
  useWorkPage,
} from '../queries/library'
import { useFieldSettings, useFormSettings, useGenreSettings } from '../queries/settings'

import type { RevisionForm } from '../components/work/revision'

const props = defineProps<{ id: number }>()
const route = useRoute()
const router = useRouter()

const page = useWorkPage(() => props.id)
const fieldSettings = useFieldSettings()
const genreSettings = useGenreSettings()
const formSettings = useFormSettings()
const load = useLoadRevision()
const save = useSaveRevision()
const remove = useDeleteWork()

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
const busy = computed(
  () => load.isLoading.value || save.isLoading.value || remove.isLoading.value,
)
// The archive files that deleting the work moves to the Trash.
const files = computed(() =>
  (work.value?.editions ?? []).flatMap(edition =>
    edition.items.flatMap(item => (item.file ? [item.file.path] : [])),
  ),
)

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

async function deleteWork(): Promise<void> {
  const deleted = await remove
    .mutateAsync(props.id)
    .then(() => true)
    .catch(() => false)
  if (deleted) {
    await router.push('/library')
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
    <div class="action-bar">
      <button type="button" :disabled="busy" @click="cancel">Cancel</button>
      <button type="submit" class="primary" :disabled="busy">Save</button>
    </div>
  </form>
  <template v-else>
    <section class="panel work" aria-labelledby="work-heading">
      <div class="heading">
        <h2 id="work-heading">Work</h2>
        <div class="toolbar">
          <DeleteDialog
            trigger="Delete work"
            :title="`Delete ${work.preferred_title}?`"
            effect="The catalogue loses the work with its editions, items, loans, subjects, and reading status. Its contributors stay."
            :files="files"
            :busy="busy"
            @confirm="deleteWork"
          />
          <span class="toolbar-gap" aria-hidden="true"></span>
          <button type="button" class="primary" :disabled="busy" @click="edit">
            Edit
          </button>
        </div>
      </div>
      <p v-if="load.error.value" class="error" role="alert">
        The editor did not load: {{ messageOf(load.error.value) }}
      </p>
      <p v-if="remove.error.value" class="error" role="alert">
        The work was not deleted: {{ messageOf(remove.error.value) }}
      </p>
      <dl>
        <dt>Preferred title</dt>
        <dd>{{ work.preferred_title }}</dd>
        <template
          v-if="work.original_title && work.original_title !== work.preferred_title"
        >
          <dt>Original title</dt>
          <dd data-test="original-title">{{ work.original_title }}</dd>
        </template>
        <dt>Type</dt>
        <dd>{{ workTypeLabel(work.work_type) }}</dd>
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
        <dd data-test="subjects">
          <span v-if="work.subjects.length === 0">None</span>
          <ul v-else class="plain">
            <li v-for="subject in work.subjects" :key="subject.key">
              {{ subject.label }}
              <span class="muted">
                ·
                {{
                  subject.evidence
                    ? `from the ${evidenceText(subject.evidence)}`
                    : 'chosen by hand'
                }}
              </span>
            </li>
          </ul>
        </dd>
        <dt>Form</dt>
        <dd data-test="form">
          {{ formLabel ?? 'None' }}
          <span v-if="isUnverified(work.form)" class="tag" data-badge="unverified"
            >Form unverified</span
          >
          <span v-else-if="work.form" class="muted">· {{ formReason(work.form) }}</span>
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
  gap: 16px;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 8px;
}

.heading h2 {
  margin: 0;
}

dl {
  display: grid;
  grid-template-columns: 10rem minmax(0, 1fr);
  gap: 4px 16px;
  margin: 0;
}

dt {
  color: var(--text-2);
}

dd {
  margin: 0;
}

.plain {
  margin: 0;
  padding: 0;
  list-style: none;
}
</style>
