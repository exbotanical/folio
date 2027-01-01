<script setup lang="ts">
import { computed } from 'vue'

import { useChange } from '../../../components/common/changes'
import { isRole, roleLabel, roleLevel, rolesOf } from '../../../lib/catalogue/roles'

import type { ContributorDraft } from '../../../api/generated/types.gen'
import type { Level } from '../../../lib/catalogue/roles'

const props = defineProps<{
  level: Level
  /** The prefix of each control's id, unique on the page. */
  idPrefix: string
  /** The key under which a chosen candidate marks the list changed. */
  change?: string
}>()
const contributors = defineModel<ContributorDraft[]>({ required: true })
const { changed, edited } = useChange(() => props.change)

const roles = computed(() => rolesOf(props.level))
const legend = computed(() =>
  props.level === 'work' ? 'Work contributors' : 'Edition contributors',
)

function replace(index: number, change: Partial<ContributorDraft>): void {
  contributors.value = contributors.value.map((person, position) =>
    position === index ? { ...person, ...change } : person,
  )
}

function setName(index: number, event: Event): void {
  if (event.target instanceof HTMLInputElement) {
    replace(index, { name: event.target.value })
  }
}

function setAuthorizedName(index: number, event: Event): void {
  if (event.target instanceof HTMLInputElement) {
    const value = event.target.value.trim()
    replace(index, { authorized_name: value === '' ? null : value })
  }
}

function setRole(index: number, event: Event): void {
  if (event.target instanceof HTMLSelectElement) {
    const { value } = event.target
    replace(index, { role: isRole(value) ? value : null })
  }
}

function add(): void {
  edited()
  contributors.value = [
    ...contributors.value,
    { name: '', role: roles.value[0]?.role ?? null },
  ]
}

function remove(index: number): void {
  edited()
  contributors.value = contributors.value.filter((_, position) => position !== index)
}

function misplaced(person: ContributorDraft): boolean {
  return person.role != null && roleLevel(person.role) !== props.level
}
</script>

<template>
  <fieldset
    class="contributors"
    :data-changed="changed ? '' : undefined"
    @input="edited"
    @change="edited"
  >
    <legend>
      {{ legend }}<span v-if="changed" class="changed-mark"> · changed</span>
    </legend>
    <p v-if="contributors.length === 0" class="muted">None.</p>
    <div
      v-for="(person, index) in contributors"
      :key="index"
      class="contributor"
      data-test="contributor"
    >
      <div class="field">
        <label :for="`${idPrefix}-${index}-name`">Name</label>
        <input
          :id="`${idPrefix}-${index}-name`"
          type="text"
          autocomplete="off"
          :value="person.name"
          @input="event => setName(index, event)"
        />
      </div>
      <div class="field">
        <label :for="`${idPrefix}-${index}-role`">Role</label>
        <select
          :id="`${idPrefix}-${index}-role`"
          :value="person.role ?? ''"
          :aria-invalid="person.role == null || misplaced(person) ? 'true' : undefined"
          :aria-describedby="
            misplaced(person) ? `${idPrefix}-${index}-problem` : undefined
          "
          @change="event => setRole(index, event)"
        >
          <option value="">No role</option>
          <option v-if="person.role && misplaced(person)" :value="person.role">
            {{ roleLabel(person.role) }}
          </option>
          <option v-for="role in roles" :key="role.role" :value="role.role">
            {{ role.label }}
          </option>
        </select>
      </div>
      <div class="field">
        <label :for="`${idPrefix}-${index}-authorized`">Authorized name</label>
        <input
          :id="`${idPrefix}-${index}-authorized`"
          type="text"
          autocomplete="off"
          :value="person.authorized_name ?? ''"
          @input="event => setAuthorizedName(index, event)"
        />
      </div>
      <button type="button" class="remove" @click="remove(index)">
        Remove<span class="visually-hidden"> {{ person.name || 'contributor' }}</span>
      </button>
      <p
        v-if="person.role && misplaced(person)"
        :id="`${idPrefix}-${index}-problem`"
        class="problem"
      >
        {{ roleLabel(person.role) }} belongs to the
        {{ level === 'work' ? 'edition' : 'work' }}.
      </p>
    </div>
    <button type="button" @click="add">Add a contributor</button>
  </fieldset>
</template>

<style scoped>
.contributor {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr)) auto;
  gap: 0 0.75rem;
  align-items: end;
}

.contributor .problem {
  grid-column: 1 / -1;
  margin-bottom: 0.5rem;
}

@media (max-width: 40rem) {
  .contributor {
    grid-template-columns: minmax(0, 1fr);
  }
}

.remove {
  margin-bottom: 0.75rem;
}
</style>
