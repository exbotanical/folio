<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { RouterLink, useRouter } from 'vue-router'

import { messageOf } from '../../api/client'
import {
  entryTitle,
  isOpen,
  originText,
  statusLabel,
} from '../components/intake/describe'
import EntryNotes from '../components/intake/EntryNotes.vue'
import EntryPhotos from '../components/intake/EntryPhotos.vue'
import CandidateList from '../components/review/CandidateList.vue'
import { assembleDraft, draftForm, withCandidate } from '../components/review/draft'
import DraftEditor from '../components/review/DraftEditor.vue'
import FileFactsList from '../components/review/FileFactsList.vue'
import { useIntakeEntry, useReject, useSaveDraft } from '../queries/intake'
import { useFieldSettings, useFormSettings, useGenreSettings } from '../queries/settings'

import type { Applied, Draft } from '../../api/generated/types.gen'
import type { DraftForm } from '../components/review/draft'

const props = defineProps<{ id: number }>()

const router = useRouter()
const entry = useIntakeEntry(() => props.id)
const fieldSettings = useFieldSettings()
const genreSettings = useGenreSettings()
const formSettings = useFormSettings()
const save = useSaveDraft()
const reject = useReject()

const form = ref<DraftForm | null>(null)
const attempted = ref(false)
const saved = ref(false)
const applied = ref<Applied | null>(null)

const fieldEntries = computed(() => fieldSettings.data.value ?? [])
const formKeys = computed(
  () => formSettings.data.value?.vocabulary.map(entry => entry.key) ?? [],
)
const assembled = computed(() =>
  form.value ? assembleDraft(form.value, fieldEntries.value, formKeys.value) : null,
)
const problems = computed(() => assembled.value?.problems ?? [])
const loaded = computed(
  () =>
    entry.data.value &&
    fieldSettings.data.value &&
    genreSettings.data.value &&
    formSettings.data.value,
)
const busy = computed(() => save.isLoading.value || reject.isLoading.value)
const title = computed(() => (entry.data.value ? entryTitle(entry.data.value) : 'Entry'))

// The form starts from the stored draft once the entry and its field settings have loaded, and
// again whenever another entry is opened.
watch(
  [() => entry.data.value?.id, () => fieldSettings.data.value],
  () => {
    const draft = entry.data.value?.proposal?.draft
    form.value =
      draft && fieldSettings.data.value
        ? draftForm(draft, fieldSettings.data.value)
        : null
    attempted.value = false
    saved.value = false
  },
  { immediate: true },
)

function choose(candidate: Draft): void {
  if (form.value) {
    form.value = withCandidate(form.value, candidate, fieldEntries.value)
    saved.value = false
  }
}

async function submit(apply: boolean): Promise<void> {
  attempted.value = true
  saved.value = false
  if (!assembled.value || problems.value.length > 0) {
    return
  }
  // A failure shows as the mutation's error.
  const result = await save
    .mutateAsync({ id: props.id, draft: assembled.value.draft, apply })
    .catch(() => null)
  if (!result) {
    return
  }
  saved.value = !apply
  applied.value = result.applied
  const counted = result.saved.proposal?.draft.edition.non_filing
  if (form.value?.edition.nonFiling === '' && counted != null) {
    form.value.edition.nonFiling = String(counted)
  }
}

async function rejectEntry(): Promise<void> {
  const rejected = await reject.mutateAsync(props.id).catch(() => null)
  if (rejected) {
    await router.push('/intake')
  }
}
</script>

<template>
  <h1 tabindex="-1">Review: {{ title }}</h1>
  <p><RouterLink to="/intake">Back to the intake queue</RouterLink></p>
  <p v-if="entry.error.value" class="error" role="alert">
    The entry did not load: {{ messageOf(entry.error.value) }}
  </p>
  <p v-else-if="!loaded">Loading the entry…</p>
  <template v-else-if="entry.data.value">
    <section class="panel summary" aria-labelledby="entry-heading">
      <h2 id="entry-heading">Entry</h2>
      <p>
        <span class="badge" :data-status="entry.data.value.status">
          {{ statusLabel(entry.data.value.status) }}
        </span>
        {{ originText(entry.data.value) }}
      </p>
      <FileFactsList
        v-if="entry.data.value.proposal?.file"
        :facts="entry.data.value.proposal.file"
      />
      <EntryNotes :entry="entry.data.value" />
      <EntryPhotos :entry="entry.data.value" />
    </section>

    <div v-if="applied" class="notice" role="status" data-test="applied">
      <p>
        Applied.
        <template v-if="applied.file"
          >The archive stores the file as {{ applied.file }}.</template
        >
        <template v-else
          >The catalogue records the physical copy as item {{ applied.item }}.</template
        >
      </p>
      <p><RouterLink to="/intake">Back to the intake queue</RouterLink></p>
    </div>
    <p v-else-if="!isOpen(entry.data.value)" class="muted">
      The entry is {{ statusLabel(entry.data.value.status).toLowerCase() }}.
    </p>
    <p v-else-if="!form" class="muted">
      The entry has no proposal yet; identify it from the intake queue.
    </p>
    <template v-else>
      <CandidateList
        :candidates="entry.data.value.proposal?.candidates ?? []"
        @choose="choose"
      />
      <form novalidate @submit.prevent="submit(true)">
        <DraftEditor
          v-model="form"
          :field-entries="fieldEntries"
          :subjects="genreSettings.data.value?.subjects ?? []"
          :forms="formSettings.data.value?.vocabulary ?? []"
        />
        <div
          v-if="attempted && problems.length > 0"
          class="panel"
          role="alert"
          data-test="problems"
        >
          <h2>The draft cannot be applied</h2>
          <ul class="error">
            <li v-for="problem in problems" :key="problem">{{ problem }}</li>
          </ul>
        </div>
        <p v-if="save.error.value" class="error" role="alert">
          {{ messageOf(save.error.value) }}
        </p>
        <p v-if="reject.error.value" class="error" role="alert">
          {{ messageOf(reject.error.value) }}
        </p>
        <p v-if="saved" role="status">The draft is saved.</p>
        <div class="actions">
          <button type="submit" class="primary" :disabled="busy">Apply</button>
          <button type="button" :disabled="busy" @click="submit(false)">
            Save draft
          </button>
          <button type="button" :disabled="busy" @click="rejectEntry">Reject</button>
        </div>
      </form>
    </template>
  </template>
</template>

<style scoped>
.summary {
  margin-bottom: 1.5rem;
}

.summary p {
  margin: 0.25rem 0;
}
</style>
