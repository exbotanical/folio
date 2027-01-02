<script setup lang="ts">
import { computed, nextTick, useTemplateRef } from 'vue'
import { RouterLink } from 'vue-router'

import { every, extend, toggle } from '../../../lib/library/selection'

import CoverThumb from './CoverThumb.vue'

import type { Badge, LibraryRow, Order, Sort } from '../../../api/generated/types.gen'
import type { Selection } from '../../../lib/library/selection'

const props = defineProps<{
  rows: readonly LibraryRow[]
  sort: Sort
  order: Order
  selection: Selection
  /** The label of each form key. */
  formLabels: ReadonlyMap<string, string>
}>()
const emit = defineEmits<{
  sort: [sort: Sort]
  select: [selection: Selection]
}>()

const BADGES: Readonly<Record<Badge, string>> = {
  pdf: 'PDF',
  epub: 'EPUB',
  audiobook: 'Audiobook',
  physical: 'Physical',
  on_loan: 'On loan',
}

const COLUMNS: readonly { sort: Sort; label: string }[] = [
  { sort: 'title', label: 'Title' },
  { sort: 'author', label: 'Author' },
  { sort: 'year', label: 'Year' },
]

const body = useTemplateRef<HTMLElement>('body')
const ids = computed(() => props.rows.map(row => row.id))
const selected = computed(() => new Set(props.selection.ids))
const all = computed(
  () => ids.value.length > 0 && ids.value.every(id => selected.value.has(id)),
)
const some = computed(() => !all.value && ids.value.some(id => selected.value.has(id)))

function ariaSort(column: Sort): 'ascending' | 'descending' | undefined {
  if (column !== props.sort) {
    return undefined
  }
  return props.order === 'asc' ? 'ascending' : 'descending'
}

function onClick(event: MouseEvent, id: number): void {
  // The selection, not the browser, sets the box.
  event.preventDefault()
  emit(
    'select',
    event.shiftKey ? extend(props.selection, ids.value, id) : toggle(props.selection, id),
  )
}

/** Moves the focus to the row's box with the arrow keys, and extends the selection with Shift. */
async function onKey(event: KeyboardEvent, index: number): Promise<void> {
  const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0
  const id = ids.value[index]
  if (event.key === ' ' && event.shiftKey && id !== undefined) {
    event.preventDefault()
    emit('select', extend(props.selection, ids.value, id))
    return
  }
  const next = ids.value[index + step]
  if (step === 0 || next === undefined) {
    return
  }
  event.preventDefault()
  if (event.shiftKey) {
    emit('select', extend(props.selection, ids.value, next))
  }
  await nextTick()
  body.value
    ?.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')
    [index + step]?.focus()
}

function selectAll(event: Event): void {
  if (event.target instanceof HTMLInputElement) {
    emit('select', every(ids.value, event.target.checked))
  }
}
</script>

<template>
  <table class="shelf">
    <caption class="visually-hidden">
      Works
    </caption>
    <thead>
      <tr>
        <th scope="col" class="select">
          <input
            type="checkbox"
            aria-label="Select every work on the page"
            :checked="all"
            :indeterminate="some"
            :disabled="rows.length === 0"
            @change="selectAll"
          />
        </th>
        <th scope="col"><span class="visually-hidden">Cover</span></th>
        <th
          v-for="column in COLUMNS"
          :key="column.sort"
          scope="col"
          :aria-sort="ariaSort(column.sort)"
        >
          <button type="button" class="sort" @click="emit('sort', column.sort)">
            {{ column.label }}
            <span v-if="column.sort === sort" aria-hidden="true">{{
              order === 'asc' ? '▲' : '▼'
            }}</span>
          </button>
        </th>
        <th scope="col">Form</th>
        <th scope="col">Copies</th>
      </tr>
    </thead>
    <tbody ref="body">
      <tr
        v-for="(row, index) in rows"
        :key="row.id"
        :class="{ chosen: selected.has(row.id) }"
        data-test="row"
      >
        <td class="select">
          <input
            type="checkbox"
            :aria-label="`Select ${row.title}`"
            :checked="selected.has(row.id)"
            @click="event => onClick(event, row.id)"
            @keydown="event => onKey(event, index)"
          />
        </td>
        <td class="cover"><CoverThumb :edition="row.cover" :title="row.title" /></td>
        <td>
          <RouterLink :to="`/works/${String(row.id)}`">{{ row.title }}</RouterLink>
        </td>
        <td>{{ row.author ?? '' }}</td>
        <td>{{ row.year ?? '' }}</td>
        <td>{{ row.form ? (formLabels.get(row.form) ?? row.form) : '' }}</td>
        <td>
          <span
            v-for="badge in row.badges"
            :key="badge"
            class="tag"
            :data-badge="badge"
            >{{ BADGES[badge] }}</span
          >
        </td>
      </tr>
    </tbody>
  </table>
</template>

<style scoped>
.shelf {
  width: 100%;
}

.shelf th,
.shelf td {
  padding: 3px 8px;
  border-bottom: 1px solid var(--line);
  vertical-align: middle;
}

.shelf tbody tr + tr > * {
  border-top: 0;
}

/* Each checkbox is a target of 24 px, as WCAG 2.2 asks. */
.shelf .select {
  width: 40px;
}

.select input {
  width: 24px;
  height: 24px;
  min-height: 24px;
}

.cover {
  width: 2.5rem;
}

.sort {
  min-height: 28px;
  padding: 2px 4px;
  border: 0;
  background: none;
  color: inherit;
  font: inherit;
  letter-spacing: inherit;
  text-transform: inherit;
}

.sort:hover {
  background: var(--surface-2);
  color: var(--text);
}

tr.chosen td {
  background: color-mix(in oklch, var(--accent) 8%, var(--surface));
}

tr.chosen td:first-child {
  box-shadow: inset 3px 0 0 var(--accent);
}
</style>
