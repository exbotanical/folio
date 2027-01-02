<script setup lang="ts">
import { nextTick, provide } from 'vue'
import { RouterLink, RouterView, useRouter } from 'vue-router'

import { apiAppearance, APPEARANCE, systemDarkPreference } from '../lib/theme/appearance'
import { useAppearance } from '../lib/theme/useAppearance'

const NAVIGATION = [
  { to: '/library', label: 'Library' },
  { to: '/intake', label: 'Intake' },
  { to: '/physical', label: 'Add physical item' },
  { to: '/settings', label: 'Settings' },
]

provide(
  APPEARANCE,
  useAppearance(systemDarkPreference(), apiAppearance(), {
    root: document.documentElement,
    head: document.head,
    window: globalThis,
  }),
)

// After a navigation to another view, its heading takes the focus, so that a screen reader
// announces it and the keyboard continues from the top of the view. A change of the same
// view's query, such as a library node or filter, leaves the focus and the scroll position.
useRouter().afterEach(async (to, from) => {
  const title = typeof to.meta.title === 'string' ? to.meta.title : 'folio'
  document.title = `${title} · folio`
  if (from.matched.length === 0 || to.path === from.path) {
    return
  }
  await nextTick()
  document.querySelector<HTMLElement>('main h1')?.focus({ preventScroll: true })
})
</script>

<template>
  <a class="skip-link" href="#main">Skip to content</a>
  <header class="appbar">
    <p class="brand">
      <span class="brand-mark" aria-hidden="true"></span>
      <span class="brand-name">folio</span>
    </p>
    <nav class="tabs-nav" aria-label="Main">
      <ul>
        <li v-for="item in NAVIGATION" :key="item.to">
          <RouterLink :to="item.to">{{ item.label }}</RouterLink>
        </li>
      </ul>
    </nav>
  </header>
  <main id="main" class="page" tabindex="-1">
    <RouterView />
  </main>
</template>
