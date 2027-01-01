<script setup lang="ts">
import { useChange } from './changes'

const props = defineProps<{
  id: string
  label: string
  /** Shows the field as required; the form checks the value. */
  required?: boolean
  inputmode?: 'decimal' | 'numeric' | 'text'
  /** The id of an element that describes the field. */
  describedby?: string
  /** The key under which a chosen candidate marks the value changed. */
  change?: string
}>()
const model = defineModel<null | string | undefined>({ required: true })
const { changed, edited } = useChange(() => props.change)

function update(event: Event): void {
  if (event.target instanceof HTMLInputElement) {
    model.value = event.target.value
    edited()
  }
}
</script>

<template>
  <div class="field" :data-changed="changed ? '' : undefined">
    <label :for="id"
      >{{ label }}<span v-if="required" class="muted"> (required)</span
      ><span v-if="changed" class="changed-mark"> · changed</span></label
    >
    <input
      :id="id"
      type="text"
      autocomplete="off"
      :inputmode="inputmode"
      :value="model ?? ''"
      :aria-required="required ? 'true' : undefined"
      :aria-describedby="describedby"
      @input="update"
    />
  </div>
</template>
