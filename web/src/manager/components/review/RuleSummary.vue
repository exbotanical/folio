<script setup lang="ts">
import { computed } from 'vue'

import { evidenceText, formReason, missingText } from '../../../lib/catalogue/evidence'

import type { FormEntry, Proposal } from '../../../api/generated/types.gen'

const props = defineProps<{ proposal: Proposal; forms: readonly FormEntry[] }>()

const rules = computed(() => props.proposal.rules)
const missing = computed(() => props.proposal.missing ?? [])
const formLabel = computed(() => {
  const key = rules.value?.form?.key
  return props.forms.find(entry => entry.key === key)?.label ?? key ?? 'None'
})
</script>

<template>
  <div class="rules" data-test="rules">
    <p v-if="missing.length > 0" class="missing" data-test="missing">
      Automatic intake does not file this entry. {{ missingText(missing) }}
    </p>
    <dl v-if="rules" class="facts">
      <dt>Form</dt>
      <dd data-test="rule-form">
        {{ formLabel }}
        <span v-if="rules.form" class="muted">· {{ formReason(rules.form) }}</span>
      </dd>
      <dt>Subjects by rule</dt>
      <dd data-test="rule-subjects">
        <span v-if="rules.subjects.length === 0" class="muted">None</span>
        <ul v-else class="plain">
          <li v-for="subject in rules.subjects" :key="subject.key">
            {{ subject.label }}
            <span v-if="subject.evidence" class="muted"
              >· from the {{ evidenceText(subject.evidence) }}</span
            >
          </li>
        </ul>
      </dd>
      <dt>Translation</dt>
      <dd data-test="rule-translation">{{ rules.is_translation ? 'Yes' : 'No' }}</dd>
    </dl>
  </div>
</template>

<style scoped>
.missing {
  padding: 6px 10px;
  border-left: 3px solid var(--warn);
  background: var(--warn-weak);
  color: var(--text);
}

.plain {
  margin: 0;
  padding: 0;
  list-style: none;
}
</style>
