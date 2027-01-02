<script setup lang="ts">
import {
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogOverlay,
  AlertDialogPortal,
  AlertDialogRoot,
  AlertDialogTitle,
  AlertDialogTrigger,
} from 'reka-ui'

defineProps<{
  /** The text of the button that opens the dialog. */
  trigger: string
  /** The name of what the trigger deletes, for screen readers, such as `File: EPUB`. */
  target?: string
  title: string
  /** What the catalogue loses and keeps. */
  effect: string
  /** The archive files that move to the Trash. */
  files: readonly string[]
  busy: boolean
}>()
const emit = defineEmits<{ confirm: [] }>()
</script>

<template>
  <AlertDialogRoot>
    <AlertDialogTrigger as="button" type="button" class="danger" :disabled="busy">
      {{ trigger }}<span v-if="target" class="visually-hidden"> {{ target }}</span>
    </AlertDialogTrigger>
    <AlertDialogPortal>
      <AlertDialogOverlay class="overlay" />
      <AlertDialogContent class="dialog panel" data-test="delete-dialog">
        <AlertDialogTitle as="h2">{{ title }}</AlertDialogTitle>
        <AlertDialogDescription as="div">
          <p>{{ effect }}</p>
          <template v-if="files.length > 0">
            <p>
              {{
                files.length === 1
                  ? 'This file moves to the Trash:'
                  : `These ${String(files.length)} files move to the Trash:`
              }}
            </p>
            <ul class="files" data-test="trash-files">
              <li v-for="file in files" :key="file">{{ file }}</li>
            </ul>
          </template>
          <p v-else>No file moves to the Trash.</p>
        </AlertDialogDescription>
        <div class="actions">
          <AlertDialogCancel as="button" type="button">Cancel</AlertDialogCancel>
          <AlertDialogAction
            as="button"
            type="button"
            class="danger"
            @click="emit('confirm')"
          >
            Delete
          </AlertDialogAction>
        </div>
      </AlertDialogContent>
    </AlertDialogPortal>
  </AlertDialogRoot>
</template>

<style scoped>
.overlay {
  position: fixed;
  inset: 0;
  z-index: 20;
  background: var(--shadow);
}

.dialog {
  position: fixed;
  top: 50%;
  left: 50%;
  z-index: 21;
  width: min(36rem, calc(100vw - 32px));
  max-height: calc(100vh - 32px);
  overflow-y: auto;
  border: 1px solid var(--line-strong);
  border-radius: var(--radius-2);
  transform: translate(-50%, -50%);
}

.dialog h2 {
  margin-top: 0;
}

.files {
  margin: 0 0 1rem;
  padding-left: 1.25rem;
  font-family: var(--font-readout);
  overflow-wrap: anywhere;
}

.danger {
  border-color: var(--tone-rejected);
  color: var(--tone-rejected);
}
</style>
