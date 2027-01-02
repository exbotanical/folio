<script setup lang="ts">
import type { FunctionalComponent } from 'vue'

withDefaults(
  defineProps<{
    /** The accessible name, which the tooltip shows on hover and keyboard focus. */
    label: string
    icon: FunctionalComponent
    /** Makes the control a link to this URL. */
    href?: string
    /** With `href`, saves the target as a file. */
    download?: boolean
    disabled?: boolean
    /** Marks a destructive action. */
    danger?: boolean
  }>(),
  { href: undefined, download: false, disabled: false, danger: false },
)
defineEmits<{ click: [event: MouseEvent] }>()
</script>

<template>
  <a
    v-if="href"
    class="icon-button"
    :class="{ danger }"
    :href="href"
    :download="download ? '' : undefined"
    :aria-label="label"
  >
    <component :is="icon" :size="16" :stroke-width="1.75" aria-hidden="true" />
    <span class="tooltip" aria-hidden="true">{{ label }}</span>
  </a>
  <button
    v-else
    type="button"
    class="icon-button"
    :class="{ danger }"
    :aria-label="label"
    :disabled="disabled"
    @click="$emit('click', $event)"
  >
    <component :is="icon" :size="16" :stroke-width="1.75" aria-hidden="true" />
    <span class="tooltip" aria-hidden="true">{{ label }}</span>
  </button>
</template>
