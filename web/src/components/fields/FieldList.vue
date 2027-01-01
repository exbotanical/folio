<script setup lang="ts">
import FieldEditor from './FieldEditor.vue'

import type { FieldEntry } from '../../api/generated/types.gen'
import type { RawField } from '../../lib/fields/values'

defineProps<{
  entries: readonly FieldEntry[]
  /** The prefix of each control's id, unique on the page. */
  idPrefix: string
}>()
const raws = defineModel<Record<string, RawField>>({ required: true })

function update(name: string, raw: RawField): void {
  raws.value = { ...raws.value, [name]: raw }
}
</script>

<template>
  <div class="field-list">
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
