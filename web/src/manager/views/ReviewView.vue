<script setup lang="ts">
import { computed, provide, reactive, ref, watch } from 'vue'
import { RouterLink, useRouter } from 'vue-router'

import { messageOf } from '../../api/client'
import { DRAFT_CHANGES } from '../../components/common/changes'
import { byteSize, formatLabel } from '../../lib/library/describe'
import {
  entryTitle,
  isOpen,
  originText,
  statusLabel,
} from '../components/intake/describe'
import EntryChecks from '../components/intake/EntryChecks.vue'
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
import RuleSummary from '../components/review/RuleSummary.vue'
import { useIntakeEntry, useReject, useSaveDraft } from '../queries/intake'
import { useFieldSettings, useFormSettings, useGenreSettings } from '../queries/settings'

import type { ApplyOutcome, DuplicateChoice } from '../../api/generated/types.gen'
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
const applied = ref<ApplyOutcome | null>(null)
// What apply does with a file of the same edition and format as an archived file.
const duplicateChoice = ref<DuplicateChoice>('skip')
const DUPLICATE_CHOICES: readonly {
  value: DuplicateChoice
  label: string
  help: string
}[] = [
  {
    value: 'skip',
    label: 'Skip',
    help: 'Closes the entry as a duplicate and leaves the inbox file where it is.',
  },
  {
    value: 'replace',
    label: 'Replace',
    help: 'Files the new file as the archived item’s file and moves the old file to the Trash.',
  },
  { value: 'keep_both', label: 'Keep both', help: 'Files the new file as another item.' },
]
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
const duplicate = computed(() => entry.data.value?.proposal?.duplicate ?? null)
const copies = computed(() => entry.data.value?.proposal?.copies ?? 0)
const blocked = computed(() => entry.data.value?.blocked ?? null)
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
    duplicateChoice.value = 'skip'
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
    .mutateAsync({
      id: props.id,
      draft: assembled.value.draft,
      apply,
      duplicate: duplicateChoice.value,
    })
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
      <RuleSummary
        v-if="entry.data.value.proposal"
        :proposal="entry.data.value.proposal"
        :forms="formSettings.data.value?.vocabulary ?? []"
      />
      <EntryNotes :entry="entry.data.value" />
      <EntryChecks :entry="entry.data.value" />
      <p v-if="copies > 0" data-test="copies">
        {{
          copies === 1
            ? 'The catalogue holds 1 physical copy of this edition.'
            : `The catalogue holds ${String(copies)} physical copies of this edition.`
        }}
      </p>
      <EntryPhotos :entry="entry.data.value" />
    </section>

    <div v-if="applied" class="notice" role="status" data-test="applied">
      <p v-if="applied.outcome === 'skipped'">
        Skipped as a duplicate of item {{ applied.duplicate_of }}; the inbox file stays
        where it is.
      </p>
      <p v-else>
        Applied.
        <template v-if="applied.file"
          >The archive stores the file as {{ applied.file }}.</template
        >
        <template v-else
          >The catalogue records the physical copy as item {{ applied.item }}.</template
        >
        <template v-if="applied.replaced">
          The replaced file {{ applied.replaced }} is in the Trash.</template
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
      <p v-if="blocked" class="error" role="alert" data-test="blocked">
        The entry cannot be applied: {{ blocked }}.
      </p>
      <form novalidate @submit.prevent="submit(true)">
        <fieldset
          v-if="duplicate && !duplicate.identical"
          class="panel duplicate"
          data-test="duplicate-choice"
        >
          <legend>The archive has this edition in this format</legend>
          <dl>
            <dt>Item</dt>
            <dd>{{ duplicate.item }}</dd>
            <dt>File name</dt>
            <dd class="path">{{ duplicate.file }}</dd>
            <dt>Format</dt>
            <dd>{{ formatLabel(duplicate.format) }}</dd>
            <dt>Size</dt>
            <dd>{{ byteSize(duplicate.byte_size) }}</dd>
          </dl>
          <div v-for="choice in DUPLICATE_CHOICES" :key="choice.value" class="choice">
            <input
              :id="`duplicate-${choice.value}`"
              v-model="duplicateChoice"
              type="radio"
              name="duplicate"
              :value="choice.value"
            />
            <label :for="`duplicate-${choice.value}`">
              {{ choice.label }}
              <span class="muted">{{ choice.help }}</span>
            </label>
          </div>
        </fieldset>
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
        <div class="action-bar">
          <button type="button" class="danger" :disabled="busy" @click="rejectEntry">
            Reject
          </button>
          <span class="toolbar-gap" aria-hidden="true"></span>
          <button type="button" :disabled="busy" @click="submit(false)">
            Save draft
          </button>
          <button type="submit" class="primary" :disabled="busy || blocked !== null">
            Apply
          </button>
        </div>
      </form>
    </template>
  </template>
</template>

<style scoped>
.summary {
  margin-bottom: 1.5rem;
}

.duplicate dl {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 0.25rem 1rem;
  margin: 0 0 0.75rem;
}

.duplicate dd {
  margin: 0;
}

.duplicate .path {
  overflow-wrap: anywhere;
}

.choice {
  display: flex;
  gap: 0.5rem;
  align-items: baseline;
  margin: 0.25rem 0;
}

.summary p {
  margin: 0.25rem 0;
}
</style>
