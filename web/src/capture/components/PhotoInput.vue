<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue'

const props = defineProps<{
  id: string
  label: string
  /** Where the photo came from, when no camera took it. */
  source?: string
}>()
const file = defineModel<File | null>({ required: true })

const preview = ref<null | string>(null)

watch(
  file,
  (current, _, onCleanup) => {
    preview.value = current ? URL.createObjectURL(current) : null
    const url = preview.value
    onCleanup(() => {
      if (url) {
        URL.revokeObjectURL(url)
      }
    })
  },
  { immediate: true },
)

onBeforeUnmount(() => {
  if (preview.value) {
    URL.revokeObjectURL(preview.value)
  }
})

function choose(event: Event): void {
  if (event.target instanceof HTMLInputElement) {
    file.value = event.target.files?.[0] ?? null
    event.target.value = ''
  }
}
</script>

<template>
  <div class="field photo">
    <label :for="props.id">{{ label }}</label>
    <input
      :id="props.id"
      type="file"
      accept="image/*"
      capture="environment"
      @change="choose"
    />
    <div v-if="preview" class="preview">
      <img :src="preview" :alt="label" />
      <p v-if="source" class="muted source">{{ source }}</p>
      <button type="button" @click="file = null">
        Remove<span class="visually-hidden"> {{ label.toLowerCase() }}</span>
      </button>
    </div>
  </div>
</template>

<style scoped>
.preview {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  align-items: end;
}

.source {
  margin: 0;
  font-size: 12.5px;
}

img {
  width: 6rem;
  height: 8rem;
  object-fit: cover;
  border: 1px solid var(--line);
  border-radius: var(--radius-1);
}
</style>
