<script setup lang="ts">
import { computed, provide, reactive, ref, watch } from 'vue'
import { RouterLink, useRouter } from 'vue-router'

import { messageOf } from '../../api/client'
import { DRAFT_CHANGES } from '../../components/common/changes'
import {
  entryTitle,
  isOpen,
  originText,
  statusLabel,
} from '../components/intake/describe'
import EntryNotes from '../components/intake/EntryNotes.vue'
import EntryPhotos from '../components/intake/EntryPhotos.vue'
import CandidateList from '../components/review/CandidateList.vue'
import {
  assembleDraft,
  changedKeys,
  draftForm,
  isDraftOf,
  manualDraft,
  withCandidate,
} from '../components/review/draft'
import DraftEditor from '../components/review/DraftEditor.vue'
import FileFactsList from '../components/review/FileFactsList.vue'
import { useIntakeEntry, useReject, useSaveDraft } from '../queries/intake'
import { useFieldSettings, useFormSettings, useGenreSettings } from '../queries/settings'

import type { Applied } from '../../api/generated/types.gen'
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
// The candidate whose values the draft has, the values its choice changed that no edit has
// touched since, and the confirmation of the choice.
const chosen = ref<null | number>(null)
const changes = reactive(new Set<string>())
const confirmation = ref<null | string>(null)

provide(DRAFT_CHANGES, {
  keys: changes,
  edited: key => {
    changes.delete(key)
  },
})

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
    const proposal = entry.data.value?.proposal
    form.value =
      proposal && fieldSettings.data.value
        ? draftForm(proposal.draft, fieldSettings.data.value)
        : null
    const index = (proposal?.candidates ?? []).findIndex(candidate =>
      isDraftOf(candidate.draft, proposal?.draft ?? candidate.draft),
    )
    chosen.value = index === -1 ? null : index
    changes.clear()
    confirmation.value = null
    attempted.value = false
    saved.value = false
  },
  { immediate: true },
)

function choose(index: number): void {
  const candidate = entry.data.value?.proposal?.candidates?.[index]
  if (!form.value || !candidate) {
    return
  }
  const next = withCandidate(form.value, candidate.draft, fieldEntries.value)
  const changed = changedKeys(form.value, next)
  form.value = next
  chosen.value = index
  changes.clear()
  for (const key of changed) {
    changes.add(key)
  }
  confirmation.value = confirmationOf(index, changed.size)
  saved.value = false
}

function confirmationOf(index: number, count: number): string {
  const candidate = `Candidate ${String(index + 1)} is in the draft`
  if (count === 0) {
    return `${candidate}; it changed no value.`
  }
  const values = count === 1 ? '1 value' : `${String(count)} values`
  return `${candidate}; it changed ${values}, marked “changed” below until edited.`
}

// A pending entry, or one whose identification failed, has no draft; a person enters it here.
function enterByHand(): void {
  if (entry.data.value) {
    form.value = draftForm(manualDraft(entry.data.value), fieldEntries.value)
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
    <div v-else-if="!form" class="panel">
      <p class="muted">
        The entry has no proposal yet. Identify it from the intake queue, or enter its
        details by hand.
      </p>
      <button type="button" class="primary" @click="enterByHand">
        Enter the details by hand
      </button>
    </div>
    <template v-else>
      <CandidateList
        :candidates="entry.data.value.proposal?.candidates ?? []"
        :chosen="chosen"
        @choose="choose"
      />
      <p v-if="confirmation" class="toast" role="status" data-test="chosen-status">
        {{ confirmation }}
      </p>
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
