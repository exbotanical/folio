<script setup lang="ts">
import { roleLabel } from '../../../lib/catalogue/roles'
import { percent, sourceLabel } from '../intake/describe'

import type {
  CandidateScore,
  Draft,
  ScoredCandidate,
} from '../../../api/generated/types.gen'

defineProps<{ candidates: readonly ScoredCandidate[] }>()
const emit = defineEmits<{ choose: [draft: Draft] }>()

const COMPONENTS: readonly {
  key: Exclude<keyof CandidateScore, 'total'>
  label: string
}[] = [
  { key: 'identifier', label: 'identifier' },
  { key: 'title', label: 'title' },
  { key: 'creators', label: 'creators' },
  { key: 'year', label: 'year' },
]

function people(draft: Draft): string {
  return [...(draft.work.contributors ?? []), ...(draft.edition.contributors ?? [])]
    .map(person =>
      person.role ? `${person.name} (${roleLabel(person.role)})` : person.name,
    )
    .join('; ')
}

function published(draft: Draft): string {
  const { publisher, place, year } = draft.edition
  return [place, publisher, year].filter(part => part != null && part !== '').join(', ')
}
</script>

<template>
  <section aria-labelledby="candidates-heading">
    <h2 id="candidates-heading">Candidates</h2>
    <p v-if="candidates.length === 0" class="muted">No source returned a candidate.</p>
    <ol v-else class="candidates">
      <li
        v-for="(candidate, index) in candidates"
        :key="index"
        class="panel"
        data-test="candidate"
      >
        <h3>
          {{
            candidate.draft.edition.title_proper || candidate.draft.work.preferred_title
          }}
        </h3>
        <p v-if="people(candidate.draft)">{{ people(candidate.draft) }}</p>
        <p v-if="published(candidate.draft)" class="muted">
          {{ published(candidate.draft) }}
        </p>
        <p>
          Score {{ percent(candidate.score.total) }}
          <span class="muted">
            (<template v-for="(component, position) in COMPONENTS" :key="component.key"
              >{{ position > 0 ? ', ' : '' }}{{ component.label }}
              {{ percent(candidate.score[component.key]) }}</template
            >)
          </span>
        </p>
        <p v-if="candidate.sources?.length" data-test="sources">
          Sources: {{ candidate.sources.map(sourceLabel).join(', ') }}
        </p>
        <button type="button" @click="emit('choose', candidate.draft)">
          Use candidate {{ index + 1 }}
        </button>
      </li>
    </ol>
  </section>
</template>

<style scoped>
.candidates {
  display: grid;
  gap: 0.75rem;
  margin: 0 0 1.5rem;
  padding: 0;
  list-style: none;
}

.candidates p {
  margin: 0.25rem 0;
}
</style>
