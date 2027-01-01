import { createRouter, createWebHashHistory } from 'vue-router'

import IntakeView from './views/IntakeView.vue'
import PhysicalView from './views/PhysicalView.vue'
import ReviewView from './views/ReviewView.vue'
import SettingsView from './views/SettingsView.vue'

import type { RouterHistory } from 'vue-router'

// The server serves the app at `/` only, so each view's path is the URL's fragment.
export function createManagerRouter(history: RouterHistory = createWebHashHistory()) {
  return createRouter({
    history,
    routes: [
      { path: '/', redirect: '/intake' },
      {
        path: '/intake',
        name: 'intake',
        component: IntakeView,
        meta: { title: 'Intake' },
      },
      {
        path: '/intake/:id(\\d+)',
        name: 'review',
        component: ReviewView,
        props: route => ({ id: Number(route.params.id) }),
        meta: { title: 'Review' },
      },
      {
        path: '/physical',
        name: 'physical',
        component: PhysicalView,
        meta: { title: 'Add physical item' },
      },
      {
        path: '/settings',
        name: 'settings',
        component: SettingsView,
        meta: { title: 'Settings' },
      },
    ],
  })
}
