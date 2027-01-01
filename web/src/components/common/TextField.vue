<script setup lang="ts">
defineProps<{
  id: string
  label: string
  /** Shows the field as required; the form checks the value. */
  required?: boolean
  inputmode?: 'decimal' | 'numeric' | 'text'
  /** The id of an element that describes the field. */
  describedby?: string
}>()
const model = defineModel<null | string | undefined>({ required: true })

function update(event: Event): void {
  if (event.target instanceof HTMLInputElement) {
    model.value = event.target.value
  }
}
</script>

<template>
  <div class="field">
    <label :for="id"
      >{{ label }}<span v-if="required" class="muted"> (required)</span></label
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
