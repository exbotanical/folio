<script setup lang="ts">
import { Copy, Download, ExternalLink } from '@lucide/vue'
import { computed, ref } from 'vue'

import { messageOf } from '../../../api/client'
import IconButton from '../../../components/common/IconButton.vue'
import { copyText, pageClipboard } from '../../../lib/clipboard'
import { fieldsOf } from '../../../lib/fields/owners'
import {
  AUDIOBOOK,
  byteSize,
  duration,
  fieldRows,
  formatLabel,
  localDate,
  utcTime,
} from '../../../lib/library/describe'
import { useDeleteItem, useLend, useOpenItem, useReturn } from '../../queries/library'

import DeleteDialog from './DeleteDialog.vue'

import type { FieldEntry, ItemPage, LendRequest } from '../../../api/generated/types.gen'

const props = defineProps<{ item: ItemPage; fieldEntries: readonly FieldEntry[] }>()

const open = useOpenItem()
const lend = useLend()
const giveBack = useReturn()
const remove = useDeleteItem()
const borrower = ref('')
const due = ref('')
const opened = ref(false)
const attempted = ref(false)

const physical = computed(() => props.item.kind === 'physical')
const audiobook = computed(() => props.item.file?.format === AUDIOBOOK)
const heading = computed(() => {
  if (physical.value) {
    return 'Physical copy'
  }
  return audiobook.value
    ? 'Audiobook'
    : `File: ${formatLabel(props.item.file?.format ?? 'file')}`
})
const deleteTitle = computed(() => {
  if (physical.value) {
    return 'Delete this physical copy?'
  }
  return audiobook.value
    ? 'Delete the audiobook folder?'
    : `Delete the ${formatLabel(props.item.file?.format ?? 'file')} file?`
})
const loan = computed(() =>
  props.item.loans.find(candidate => candidate.returned_at == null),
)
const fields = computed(() =>
  fieldRows(
    fieldsOf(props.fieldEntries, physical.value ? 'physical' : 'file'),
    props.item.fields,
  ),
)
const lendProblem = computed(() => {
  if (borrower.value.trim() === '') {
    return 'Enter the borrower.'
  }
  return due.value.trim() === '' || /^\d{4}-\d{2}-\d{2}$/.test(due.value.trim())
    ? null
    : 'The due date is not written YYYY-MM-DD.'
})
const error = computed(
  () =>
    open.error.value ?? lend.error.value ?? giveBack.error.value ?? remove.error.value,
)
const files = computed(() => (props.item.file ? [props.item.file.path] : []))
const copied = ref<null | string>(null)

async function copyPath(): Promise<void> {
  const path = props.item.absolute_path
  if (path == null) {
    return
  }
  const done = await copyText(path, pageClipboard())
  copied.value = done
    ? `Copied the path ${path}.`
    : `The browser did not copy the path; select it to copy it: ${path}`
}

async function openFile(): Promise<void> {
  opened.value = false
  opened.value = await open
    .mutateAsync(props.item.id)
    .then(() => true)
    .catch(() => false)
}

function loanRequest(): LendRequest {
  const dueAt = due.value.trim()
  return {
    borrower: borrower.value.trim(),
    loaned_at: localDate(),
    due_at: dueAt === '' ? null : dueAt,
  }
}

function clearLoan(): void {
  borrower.value = ''
  due.value = ''
  attempted.value = false
}

async function submitLoan(): Promise<void> {
  attempted.value = true
  if (lendProblem.value !== null) {
    return
  }
  const lent = await lend
    .mutateAsync({ item: props.item.id, loan: loanRequest() })
    .catch(() => null)
  if (lent) {
    clearLoan()
  }
}

async function deleteItem(): Promise<void> {
  await remove.mutateAsync(props.item.id).catch(() => null)
}

async function returnCopy(): Promise<void> {
  if (loan.value) {
    await giveBack
      .mutateAsync({ loan: loan.value.id, date: localDate() })
      .catch(() => null)
  }
}
</script>

<template>
  <article class="item" :aria-labelledby="`item-${item.id}-heading`" data-test="item">
    <header class="item-head">
      <h3 :id="`item-${item.id}-heading`">
        {{ heading }}
        <span v-if="loan" class="tag" data-badge="on_loan">On loan</span>
      </h3>
      <div class="toolbar" role="group" :aria-label="`Actions on ${heading}`">
        <template v-if="item.file">
          <IconButton
            :label="
              audiobook
                ? `Open the folder of ${heading} on the desktop`
                : `Open ${heading} in the desktop reader`
            "
            :icon="ExternalLink"
            :disabled="open.isLoading.value"
            @click="openFile"
          />
          <IconButton
            :label="
              audiobook ? `Download ${heading} as a ZIP archive` : `Download ${heading}`
            "
            :icon="Download"
            :href="`files/${item.id}?download=1`"
            download
          />
          <IconButton
            v-if="item.absolute_path"
            :label="`Copy the path of ${heading}`"
            :icon="Copy"
            data-test="copy-path"
            @click="copyPath"
          />
        </template>
        <span class="toolbar-gap" aria-hidden="true"></span>
        <DeleteDialog
          icon
          trigger="Delete"
          :target="heading"
          :title="deleteTitle"
          effect="The catalogue loses the item with its loans; the edition, its other items, and the work stay."
          :files="files"
          :busy="remove.isLoading.value"
          @confirm="deleteItem"
        />
      </div>
    </header>
    <p v-if="copied" class="toast" role="status" data-test="copied">{{ copied }}</p>
    <p v-if="opened" class="toast" role="status">
      {{
        audiobook ? 'The desktop opens the folder.' : 'The desktop reader opens the file.'
      }}
    </p>
    <dl>
      <template v-if="item.file">
        <dt>Size</dt>
        <dd>{{ byteSize(item.file.byte_size) }}</dd>
        <template v-if="item.file.audio">
          <dt>Tracks</dt>
          <dd data-test="tracks">{{ item.file.audio.tracks }}</dd>
          <dt>Duration</dt>
          <dd data-test="duration">{{ duration(item.file.audio.duration_seconds) }}</dd>
        </template>
        <dt>{{ audiobook ? 'Folder name' : 'File name' }}</dt>
        <dd class="path">{{ item.file.path }}</dd>
        <template v-if="item.absolute_path">
          <dt>Path</dt>
          <dd class="path mono" data-test="absolute-path">{{ item.absolute_path }}</dd>
        </template>
      </template>
      <template v-if="physical">
        <dt>Shelf location</dt>
        <dd>{{ item.shelf.length === 0 ? 'Not shelved' : item.shelf.join(' › ') }}</dd>
      </template>
      <template v-for="field in fields" :key="field.name">
        <dt>{{ field.label }}</dt>
        <dd>{{ field.text }}</dd>
      </template>
      <template v-if="item.progress">
        <dt>KOReader progress</dt>
        <dd data-test="progress">
          {{ Math.round(item.progress.percentage * 100) }}% on {{ item.progress.device }},
          {{ utcTime(item.progress.timestamp) }}
        </dd>
      </template>
      <template v-if="item.notes">
        <dt>Notes</dt>
        <dd>{{ item.notes }}</dd>
      </template>
    </dl>
    <div v-if="physical">
      <div v-if="loan" class="actions">
        <p>
          Lent to {{ loan.borrower }} on {{ loan.loaned_at
          }}<template v-if="loan.due_at">, due {{ loan.due_at }}</template
          >.
        </p>
        <button type="button" :disabled="giveBack.isLoading.value" @click="returnCopy">
          Return
        </button>
      </div>
      <form v-else class="lend" novalidate @submit.prevent="submitLoan">
        <div class="field">
          <label :for="`lend-${item.id}-borrower`">Borrower</label>
          <input
            :id="`lend-${item.id}-borrower`"
            v-model="borrower"
            type="text"
            autocomplete="off"
          />
        </div>
        <div class="field">
          <label :for="`lend-${item.id}-due`">Due, YYYY-MM-DD</label>
          <input
            :id="`lend-${item.id}-due`"
            v-model="due"
            type="text"
            inputmode="numeric"
            autocomplete="off"
          />
        </div>
        <div class="actions">
          <button type="submit" :disabled="lend.isLoading.value">Lend</button>
        </div>
      </form>
      <p v-if="attempted && lendProblem" class="error" role="alert">{{ lendProblem }}</p>
    </div>
    <p v-if="error" class="error" role="alert">{{ messageOf(error) }}</p>
  </article>
</template>

<style scoped>
.item {
  padding: 10px 0;
  border-top: 1px solid var(--line);
}

.item-head {
  display: flex;
  gap: 12px;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 6px;
}

.item h3 {
  display: flex;
  gap: 8px;
  align-items: center;
  margin: 0;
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

.path {
  overflow-wrap: anywhere;
}

.actions p {
  margin: 0;
}

.lend {
  display: flex;
  flex-wrap: wrap;
  gap: 0 1rem;
  align-items: end;
}

.lend .actions {
  margin-bottom: 0.75rem;
}

.tag {
  padding: 0 0.4rem;
  border: 1px solid var(--tone-review);
  border-radius: 0.25rem;
  font-size: 0.8rem;
}
</style>
