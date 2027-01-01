<script setup lang="ts">
import { writeBlockText } from './describe'

import type { IntakeEntryView } from '../../../api/generated/types.gen'

defineProps<{ entry: IntakeEntryView }>()
</script>

<template>
  <div class="entry-notes">
    <p v-if="entry.error" class="error" data-test="entry-error">
      Identification failed: {{ entry.error }}
    </p>
    <p v-if="entry.proposal?.write_block" class="notice" data-test="write-block">
      {{ writeBlockText(entry.proposal.write_block) }}
    </p>
    <ul
      v-if="entry.proposal?.lookup_errors?.length"
      class="error"
      data-test="lookup-errors"
    >
      <li v-for="error in entry.proposal.lookup_errors" :key="error">
        A lookup failed: {{ error }}
      </li>
    </ul>
  </div>
</template>
