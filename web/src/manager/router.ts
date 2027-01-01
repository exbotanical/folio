import { createRouter, createWebHashHistory } from 'vue-router'

import IntakeView from './views/IntakeView.vue'
import PhysicalView from './views/PhysicalView.vue'
import ReviewView from './views/ReviewView.vue'
import SettingsView from './views/SettingsView.vue'
import ShelfView from './views/ShelfView.vue'
import WorkPageView from './views/WorkPageView.vue'

import type { RouterHistory } from 'vue-router'

// The server serves the app at one path, its base, so each view's path is the URL's fragment. Back and
// forward restore the scroll position, another view opens at its top, and a change of the same
// view's query, such as a library node, filter, or sort, keeps the position.
export function createManagerRouter(history: RouterHistory = createWebHashHistory()) {
  return createRouter({
    history,
    scrollBehavior: (to, from, saved) => {
      if (saved) {
        return saved
      }
      return to.path === from.path ? false : { top: 0 }
    },
    routes: [
      { path: '/', redirect: '/library' },
      {
        path: '/library',
        name: 'library',
        component: ShelfView,
        meta: { title: 'Library' },
      },
      {
        path: '/works/:id(\\d+)',
        name: 'work',
        component: WorkPageView,
        props: route => ({ id: Number(route.params.id) }),
        meta: { title: 'Work' },
      },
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
