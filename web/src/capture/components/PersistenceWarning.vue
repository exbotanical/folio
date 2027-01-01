<script setup lang="ts">
import type { Persistence } from '../storage/persistence'

defineProps<{ persistence: null | Persistence }>()
</script>

<template>
  <p
    v-if="persistence === 'unavailable'"
    class="notice"
    role="alert"
    data-test="no-storage"
  >
    Captures cannot be stored on this device, because the browser does not let the app
    keep data, as in a private window. A capture uploads while the phone is online; a
    capture that waits to upload is lost when the app closes.
  </p>
  <p
    v-else-if="persistence === 'transient' || persistence === 'unsupported'"
    class="notice"
    role="status"
    data-test="persistence-warning"
  >
    <template v-if="persistence === 'transient'">
      The browser may delete captures that wait to upload when the phone runs short of
      storage. Installing the app to the home screen lets the browser keep them.
    </template>
    <template v-else>
      This browser cannot keep the app's storage, so it may delete captures that wait to
      upload.
    </template>
  </p>
</template>
