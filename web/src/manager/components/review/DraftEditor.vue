<script setup lang="ts">
import EditionEditor from './EditionEditor.vue'
import ItemEditor from './ItemEditor.vue'
import WorkEditor from './WorkEditor.vue'

import type {
  FieldEntry,
  FormEntry,
  SubjectEntry,
} from '../../../api/generated/types.gen'
import type { DraftForm } from './draft'

defineProps<{
  fieldEntries: readonly FieldEntry[]
  subjects: readonly SubjectEntry[]
  forms: readonly FormEntry[]
}>()
const form = defineModel<DraftForm>({ required: true })
</script>

<template>
  <WorkEditor
    v-model="form.work"
    :field-entries="fieldEntries"
    :subjects="subjects"
    :forms="forms"
  />
  <EditionEditor v-model="form.edition" :field-entries="fieldEntries" />
  <ItemEditor v-model="form.item" :field-entries="fieldEntries" />
</template>
