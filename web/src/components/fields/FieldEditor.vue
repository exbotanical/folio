<script setup lang="ts">
import { computed } from 'vue'

import { emptyRaw, fieldLabel, parseField, valueLabel } from '../../lib/fields/values'

import type { FieldEntry } from '../../api/generated/types.gen'
import type { RawField } from '../../lib/fields/values'

const props = defineProps<{
  entry: FieldEntry
  /** The id of the field's control, unique on the page. */
  id: string
}>()
const model = defineModel<RawField>({ default: emptyRaw })

const label = computed(() => fieldLabel(props.entry))
const problemId = computed(() => `${props.id}-problem`)
const parsed = computed(() => parseField(props.entry, model.value))
const problem = computed(() => (parsed.value.ok ? null : parsed.value.problem))
const choices = computed(() =>
  props.entry.type === 'boolean'
    ? [
        { value: 'true', label: 'Yes' },
        { value: 'false', label: 'No' },
      ]
    : (props.entry.values ?? []).map(value => ({ value, label: valueLabel(value) })),
)

function setText(event: Event): void {
  if (
    event.target instanceof HTMLInputElement ||
    event.target instanceof HTMLSelectElement
  ) {
    model.value = { ...model.value, text: event.target.value }
  }
}

function setCurrency(event: Event): void {
  if (event.target instanceof HTMLInputElement) {
    model.value = { ...model.value, currency: event.target.value.toUpperCase() }
  }
}
</script>

<template>
  <fieldset
    v-if="entry.type === 'money'"
    class="field money"
    :aria-describedby="problem ? problemId : undefined"
    data-test="field"
  >
    <legend>{{ label }}</legend>
    <div class="money-parts">
      <label :for="id">Amount</label>
      <input
        :id="id"
        type="text"
        inputmode="decimal"
        autocomplete="off"
        :value="model.text"
        :aria-invalid="problem ? 'true' : undefined"
        @input="setText"
      />
      <label :for="`${id}-currency`">Currency</label>
      <input
        :id="`${id}-currency`"
        class="currency"
        type="text"
        maxlength="3"
        autocapitalize="characters"
        autocomplete="off"
        placeholder="USD"
        :value="model.currency"
        :aria-invalid="problem ? 'true' : undefined"
        @input="setCurrency"
      />
    </div>
    <p v-if="problem" :id="problemId" class="problem">{{ problem }}</p>
  </fieldset>
  <div v-else class="field" data-test="field">
    <label :for="id">{{ label }}</label>
    <select
      v-if="entry.type === 'boolean' || entry.type === 'enum'"
      :id="id"
      :value="model.text"
      :aria-invalid="problem ? 'true' : undefined"
      :aria-describedby="problem ? problemId : undefined"
      @change="setText"
    >
      <option value="">Not set</option>
      <option v-for="choice in choices" :key="choice.value" :value="choice.value">
        {{ choice.label }}
      </option>
    </select>
    <input
      v-else
      :id="id"
      :type="entry.type === 'date' ? 'date' : 'text'"
      :inputmode="
        entry.type === 'integer'
          ? 'numeric'
          : entry.type === 'decimal'
            ? 'decimal'
            : undefined
      "
      autocomplete="off"
      :value="model.text"
      :aria-invalid="problem ? 'true' : undefined"
      :aria-describedby="problem ? problemId : undefined"
      @input="setText"
    />
    <p v-if="problem" :id="problemId" class="problem">{{ problem }}</p>
  </div>
</template>
