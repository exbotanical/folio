<script setup lang="ts">
import { computed } from 'vue'

import { messageOf } from '../../../api/client'
import { useTrashEntry } from '../../queries/intake'

import {
  checkLabel,
  checkName,
  checkText,
  duplicateText,
  entryTitle,
  hasFinding,
  isOpen,
} from './describe'

import type { IntakeEntryView } from '../../../api/generated/types.gen'

const props = defineProps<{ entry: IntakeEntryView }>()

const trash = useTrashEntry()
const duplicate = computed(() => props.entry.proposal?.duplicate ?? null)
const discardable = computed(() => isOpen(props.entry) && hasFinding(props.entry))
</script>

<template>
  <div class="entry-checks">
    <ul v-if="entry.checks.length > 0" class="checks" data-test="checks">
      <li v-for="check in entry.checks" :key="check.name" :data-outcome="check.outcome">
        <span class="badge" :data-check="check.outcome">
          {{ checkName(check.name) }}: {{ checkLabel(check.outcome) }}
        </span>
        {{ checkText(check) }}
        <p v-if="check.warning" class="notice" data-test="check-warning">
          {{ check.warning }}
        </p>
      </li>
    </ul>
    <p v-if="duplicate" class="notice" data-test="duplicate">
      {{ duplicateText(duplicate) }}
    </p>
    <div v-if="discardable" class="actions">
      <button
        type="button"
        class="danger"
        :disabled="trash.isLoading.value"
        @click="trash.mutate(entry.id)"
      >
        Move to Trash<span class="visually-hidden"> {{ entryTitle(entry) }}</span>
      </button>
    </div>
    <p v-if="trash.error.value" class="error" role="alert">
      The files were not moved to the Trash: {{ messageOf(trash.error.value) }}
    </p>
  </div>
</template>

<style scoped>
.checks {
  margin: 0.25rem 0;
  padding: 0;
  list-style: none;
}

.checks li {
  margin: 0.25rem 0;
}

.checks .notice {
  margin: 0.25rem 0 0;
}

.danger {
  border-color: var(--tone-rejected);
  color: var(--tone-rejected);
}
</style>
