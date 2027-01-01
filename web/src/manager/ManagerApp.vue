<script setup lang="ts">
import { nextTick } from 'vue'
import { RouterLink, RouterView, useRouter } from 'vue-router'

const NAVIGATION = [
  { to: '/library', label: 'Library' },
  { to: '/intake', label: 'Intake' },
  { to: '/physical', label: 'Add physical item' },
  { to: '/settings', label: 'Settings' },
]

// After a navigation, the new view's heading takes the focus, so that a screen reader announces
// it and the keyboard continues from the top of the view.
useRouter().afterEach(async (to, from) => {
  const title = typeof to.meta.title === 'string' ? to.meta.title : 'folio'
  document.title = `${title} · folio`
  if (from.matched.length === 0) {
    return
  }
  await nextTick()
  document.querySelector<HTMLElement>('main h1')?.focus()
})
</script>

<template>
  <a class="skip-link" href="#main">Skip to content</a>
  <header class="app-header">
    <p class="app-name">folio</p>
    <nav aria-label="Main">
      <ul>
        <li v-for="item in NAVIGATION" :key="item.to">
          <RouterLink :to="item.to">{{ item.label }}</RouterLink>
        </li>
      </ul>
    </nav>
  </header>
  <main id="main" tabindex="-1">
    <RouterView />
  </main>
</template>

<style scoped>
.app-header {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 2rem;
  align-items: center;
  padding: 0.75rem 1.5rem;
  border-bottom: 1px solid var(--line);
  background: var(--surface);
}

.app-name {
  margin: 0;
  font-weight: 700;
  font-size: 1.15rem;
}

nav ul {
  display: flex;
  flex-wrap: wrap;
  gap: 1rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

nav a {
  display: inline-block;
  padding: 0.25rem 0;
}

nav a.router-link-active {
  font-weight: 700;
  text-decoration-thickness: 3px;
}

main {
  max-width: 72rem;
  margin: 0 auto;
  padding: 1.5rem;
}

main:focus {
  outline: none;
}
</style>
