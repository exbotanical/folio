<script setup lang="ts">
import { roleLabel } from '../../../lib/catalogue/roles'
import { percent, sourceLabel } from '../intake/describe'

import type {
  CandidateScore,
  Draft,
  ScoredCandidate,
} from '../../../api/generated/types.gen'

defineProps<{
  candidates: readonly ScoredCandidate[]
  /** The position of the candidate whose values the draft has, or `null` for none. */
  chosen: null | number
}>()
const emit = defineEmits<{ choose: [index: number] }>()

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
        class="panel candidate"
        :aria-current="index === chosen ? 'true' : undefined"
        :data-chosen="index === chosen ? '' : undefined"
        data-test="candidate"
      >
        <div class="candidate-head">
          <h3>
            {{
              candidate.draft.edition.title_proper || candidate.draft.work.preferred_title
            }}
          </h3>
          <span v-if="index === chosen" class="chosen-mark" data-test="chosen">
            <span aria-hidden="true">✓</span> In the draft
          </span>
        </div>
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
        <button
          type="button"
          :class="{ primary: index !== chosen }"
          :aria-pressed="index === chosen ? 'true' : 'false'"
          @click="emit('choose', index)"
        >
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

.candidate {
  margin: 0;
  border-left: 4px solid transparent;
}

.candidate[data-chosen] {
  border-color: var(--accent);
  box-shadow: inset 0 0 0 1px var(--accent);
}

.candidate-head {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 12px;
  align-items: baseline;
  justify-content: space-between;
}

.chosen-mark {
  padding: 1px 8px;
  border-radius: var(--radius-1);
  background: var(--accent-weak);
  color: var(--accent-ink);
  font-family: var(--label-font);
  font-size: 12px;
  font-weight: 600;
  letter-spacing: var(--label-tracking);
  text-transform: var(--label-case);
}
</style>
