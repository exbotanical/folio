<script setup lang="ts">
import { computed } from 'vue'
import { RouterLink } from 'vue-router'

import { messageOf } from '../../../api/client'
import { isUnverified, missingText } from '../../../lib/catalogue/evidence'
import { useIdentify } from '../../queries/intake'

import { entryTitle, isOpen, originText, percent, statusLabel } from './describe'
import EntryChecks from './EntryChecks.vue'
import EntryNotes from './EntryNotes.vue'
import EntryPhotos from './EntryPhotos.vue'

import type { IntakeEntryView } from '../../../api/generated/types.gen'

const props = defineProps<{ entry: IntakeEntryView }>()

const identify = useIdentify()
const title = computed(() => entryTitle(props.entry))
const topScore = computed(() => props.entry.proposal?.candidates?.[0]?.score.total)
const pending = computed(() => props.entry.status === 'pending')
const missing = computed(() => props.entry.proposal?.missing ?? [])
const unverified = computed(
  () => isOpen(props.entry) && isUnverified(props.entry.proposal?.rules?.form),
)
</script>

<template>
  <article
    class="entry panel"
    :aria-labelledby="`entry-${entry.id}-title`"
    data-test="entry"
  >
    <header class="entry-header">
      <h3 :id="`entry-${entry.id}-title`">{{ title }}</h3>
      <span class="badge" :data-status="entry.status">{{
        statusLabel(entry.status)
      }}</span>
      <span v-if="entry.applied_automatically" class="tag" data-test="automatic">
        Applied automatically
      </span>
      <span v-if="entry.blocked" class="tag" data-badge="blocked" data-test="blocked">
        Blocked
      </span>
      <span v-if="entry.proposal?.duplicate" class="tag" data-badge="duplicate">
        Duplicate
      </span>
    </header>
    <p class="muted">
      {{ originText(entry) }}
      <template v-if="topScore !== undefined">
        · top candidate {{ percent(topScore) }}</template
      >
    </p>
    <p v-if="isOpen(entry) && missing.length > 0" class="muted" data-test="missing">
      {{ missingText(missing) }}
    </p>
    <p v-if="unverified" class="muted" data-test="form-unverified">Form unverified</p>
    <EntryNotes :entry="entry" />
    <EntryChecks :entry="entry" />
    <EntryPhotos :entry="entry" />
    <div v-if="isOpen(entry)" class="actions">
      <button
        type="button"
        :disabled="identify.isLoading.value"
        :aria-label="`Identify ${title}`"
        @click="identify.mutate(entry.id)"
      >
        {{ identify.isLoading.value ? 'Identifying…' : 'Identify' }}
      </button>
      <RouterLink
        :to="`/intake/${entry.id}`"
        :aria-label="`${pending ? 'Enter by hand' : 'Review'} ${title}`"
      >
        {{ pending ? 'Enter by hand' : 'Review' }}
      </RouterLink>
    </div>
    <p v-else-if="entry.applied_work != null" class="actions">
      <RouterLink
        :to="{ path: `/works/${String(entry.applied_work)}`, query: { edit: '1' } }"
        :aria-label="`Edit the filed work of ${title}`"
        data-test="edit-work"
      >
        Edit the filed work
      </RouterLink>
    </p>
    <p v-if="identify.error.value" class="error" role="alert">
      {{ messageOf(identify.error.value) }}
    </p>
  </article>
</template>

<style scoped>
.entry-header {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 1rem;
  align-items: baseline;
}

.entry-header h3 {
  margin: 0;
}

.entry p {
  margin: 0.25rem 0;
}

.actions {
  margin-top: 0.5rem;
}
</style>
