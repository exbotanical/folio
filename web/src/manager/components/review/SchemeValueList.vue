<script
  setup
  lang="ts"
  generic="S extends string, T extends { scheme: S; value: string }"
>
import { computed } from 'vue'

import { useChange } from '../../../components/common/changes'

const props = defineProps<{
  legend: string
  /** The prefix of each control's id, unique on the page. */
  idPrefix: string
  /** The schemes in the order the picker lists them, with their labels. */
  schemes: readonly { scheme: S; label: string }[]
  /** A new row of the first scheme. */
  blank: () => T
  /** The key under which a chosen candidate marks the list changed. */
  change?: string
}>()
const rows = defineModel<T[]>({ required: true })
const { changed, edited } = useChange(() => props.change)

const labels = computed(
  () => new Map(props.schemes.map(({ scheme, label }) => [scheme, label])),
)

function replace(index: number, change: (row: T) => T): void {
  rows.value = rows.value.map((row, position) => (position === index ? change(row) : row))
}

function setScheme(index: number, event: Event): void {
  if (event.target instanceof HTMLSelectElement) {
    const { value } = event.target
    const scheme = props.schemes.find(option => option.scheme === value)?.scheme
    if (scheme !== undefined) {
      replace(index, row => ({ ...row, scheme }))
    }
  }
}

// An added or removed row is an edit of the list.
function clicked(event: MouseEvent): void {
  if (event.target instanceof Element && event.target.closest('button')) {
    edited()
  }
}

function setValue(index: number, event: Event): void {
  if (event.target instanceof HTMLInputElement) {
    const { value } = event.target
    replace(index, row => ({ ...row, value }))
  }
}
</script>

<template>
  <fieldset
    class="scheme-values"
    :data-changed="changed ? '' : undefined"
    @input="edited"
    @change="edited"
    @click="clicked"
  >
    <legend>
      {{ legend }}<span v-if="changed" class="changed-mark"> · changed</span>
    </legend>
    <p v-if="rows.length === 0" class="muted">None.</p>
    <div v-for="(row, index) in rows" :key="index" class="row" data-test="scheme-value">
      <div class="field">
        <label :for="`${idPrefix}-${index}-scheme`">Scheme</label>
        <select
          :id="`${idPrefix}-${index}-scheme`"
          :value="row.scheme"
          @change="event => setScheme(index, event)"
        >
          <option v-for="option in schemes" :key="option.scheme" :value="option.scheme">
            {{ option.label }}
          </option>
        </select>
      </div>
      <div class="field">
        <label :for="`${idPrefix}-${index}-value`">Value</label>
        <input
          :id="`${idPrefix}-${index}-value`"
          type="text"
          autocomplete="off"
          :value="row.value"
          @input="event => setValue(index, event)"
        />
      </div>
      <button
        type="button"
        @click="rows = rows.filter((_, position) => position !== index)"
      >
        Remove<span class="visually-hidden">
          {{ labels.get(row.scheme) }} {{ row.value }}</span
        >
      </button>
    </div>
    <button type="button" @click="rows = [...rows, blank()]">Add</button>
  </fieldset>
</template>

<style scoped>
.row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 3fr) auto;
  gap: 0 0.75rem;
  align-items: end;
}

.row button {
  margin-bottom: 0.75rem;
}
</style>
