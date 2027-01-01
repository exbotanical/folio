import { PiniaColada } from '@pinia/colada'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia } from 'pinia'
import { createMemoryHistory } from 'vue-router'

import ManagerApp from '../../src/manager/ManagerApp.vue'
import { createManagerRouter } from '../../src/manager/router'

/** Mounts the manager app at `path` in the document and waits for its requests. */
export async function mountManager(path: string) {
  const router = createManagerRouter(createMemoryHistory())
  await router.push(path)
  const wrapper = mount(ManagerApp, {
    attachTo: document.body,
    global: { plugins: [createPinia(), PiniaColada, router] },
  })
  await router.isReady()
  await settle()
  return { wrapper, router }
}

/** Waits for the pending requests and the renders that follow them. */
export async function settle(): Promise<void> {
  for (let round = 0; round < 5; round += 1) {
    await flushPromises()
    await new Promise(resolve => {
      setTimeout(resolve, 0)
    })
  }
}
