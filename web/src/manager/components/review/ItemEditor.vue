<script setup lang="ts">
import { computed } from 'vue'

import FieldList from '../../../components/fields/FieldList.vue'
import { fieldsOf } from '../../../lib/fields/owners'

import { itemOwner } from './draft'

import type { FieldEntry } from '../../../api/generated/types.gen'
import type { ItemForm } from './draft'

const props = withDefaults(
  defineProps<{
    fieldEntries: readonly FieldEntry[]
    /** The prefix of each control's id, unique on the page. */
    idPrefix?: string
    /** The heading; the item's kind when absent. */
    heading?: string
  }>(),
  { idPrefix: 'item' },
)
const form = defineModel<ItemForm>({ required: true })

const itemFields = computed(() =>
  fieldsOf(props.fieldEntries, itemOwner(form.value.draft)),
)
const title = computed(
  () =>
    props.heading ?? (form.value.draft.kind === 'physical' ? 'Physical copy' : 'File'),
)
const id = (name: string) => `${props.idPrefix}-${name}`
</script>

<template>
  <section class="panel" :aria-labelledby="id('heading')">
    <h2 :id="id('heading')">{{ title }}</h2>
    <FieldList
      v-if="itemFields.length > 0"
      v-model="form.fields"
      :entries="itemFields"
      :id-prefix="id('field')"
    />
    <div class="field">
      <label :for="id('notes')">Notes</label>
      <textarea :id="id('notes')" v-model="form.draft.notes" rows="3"></textarea>
    </div>
  </section>
</template>

<style scoped>
section {
  margin-bottom: 1rem;
}
</style>
