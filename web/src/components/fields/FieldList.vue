<script setup lang="ts">
import { useChange } from '../common/changes'

import FieldEditor from './FieldEditor.vue'

import type { FieldEntry } from '../../api/generated/types.gen'
import type { RawField } from '../../lib/fields/values'

const props = defineProps<{
  entries: readonly FieldEntry[]
  /** The prefix of each control's id, unique on the page. */
  idPrefix: string
  /** The key under which a chosen candidate marks the fields changed. */
  change?: string
}>()
const raws = defineModel<Record<string, RawField>>({ required: true })
const { changed, edited } = useChange(() => props.change)

function update(name: string, raw: RawField): void {
  raws.value = { ...raws.value, [name]: raw }
}
</script>

<template>
  <div
    class="field-list"
    :data-changed="changed ? '' : undefined"
    @input="edited"
    @change="edited"
  >
    <FieldEditor
      v-for="entry in entries"
      :id="`${idPrefix}-${entry.name}`"
      :key="entry.name"
      :entry="entry"
      :model-value="raws[entry.name]"
      @update:model-value="raw => update(entry.name, raw)"
    />
  </div>
</template>
