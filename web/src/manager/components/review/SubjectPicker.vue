<script setup lang="ts">
import { useChange } from '../../../components/common/changes'

import type { SubjectEntry } from '../../../api/generated/types.gen'

const props = defineProps<{
  subjects: readonly SubjectEntry[]
  /** The prefix of each control's id, unique on the page. */
  idPrefix: string
  /** The key under which a chosen candidate marks the subjects changed. */
  change?: string
}>()
const keys = defineModel<string[]>({ required: true })
const { changed, edited } = useChange(() => props.change)

/** The depth of a node in the tree, from 0 for a top-level subject. */
function depth(subject: SubjectEntry): number {
  return subject.key.split('/').length - 1
}

function toggle(key: string, event: Event): void {
  if (event.target instanceof HTMLInputElement) {
    keys.value = event.target.checked
      ? [...keys.value, key]
      : keys.value.filter(selected => selected !== key)
  }
}
</script>

<template>
  <fieldset class="subjects" :data-changed="changed ? '' : undefined" @change="edited">
    <legend>Subjects<span v-if="changed" class="changed-mark"> · changed</span></legend>
    <p class="muted">The genre rules add the subjects that the classifications match.</p>
    <ul>
      <li
        v-for="subject in subjects"
        :key="subject.key"
        :style="{ paddingInlineStart: `${depth(subject) * 1.5}rem` }"
      >
        <input
          :id="`${idPrefix}-${subject.key}`"
          type="checkbox"
          :checked="keys.includes(subject.key)"
          @change="event => toggle(subject.key, event)"
        />
        <label :for="`${idPrefix}-${subject.key}`">{{ subject.label }}</label>
      </li>
    </ul>
  </fieldset>
</template>

<style scoped>
ul {
  columns: 18rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

li {
  display: flex;
  gap: 0.5rem;
  align-items: center;
  min-height: 2rem;
  break-inside: avoid;
}

input {
  min-height: auto;
  width: 1.1rem;
  height: 1.1rem;
}
</style>
