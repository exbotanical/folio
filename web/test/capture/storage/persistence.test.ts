import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'

import PersistenceWarning from '../../../src/capture/components/PersistenceWarning.vue'
import { ensurePersistence } from '../../../src/capture/storage/persistence'

import type { Persistence } from '../../../src/capture/storage/persistence'

function storage(persisted: boolean, granted: boolean) {
  const calls: string[] = []
  return {
    calls,
    manager: {
      persisted: async () => {
        calls.push('persisted')
        return persisted
      },
      persist: async () => {
        calls.push('persist')
        return granted
      },
    },
  }
}

describe('ensurePersistence', () => {
  it.each<[boolean, boolean, Persistence, string[]]>([
    [true, false, 'persisted', ['persisted']],
    [false, true, 'persisted', ['persisted', 'persist']],
    [false, false, 'transient', ['persisted', 'persist']],
  ])('persisted %s and granted %s is %s', async (persisted, granted, expected, calls) => {
    const fake = storage(persisted, granted)
    expect([await ensurePersistence(fake.manager), fake.calls]).toEqual([expected, calls])
  })

  it('is unsupported without the Storage API', async () => {
    expect(await ensurePersistence(undefined)).toBe('unsupported')
  })
})

describe('PersistenceWarning', () => {
  it.each<[null | Persistence, boolean]>([
    [null, false],
    ['persisted', false],
    ['transient', true],
    ['unsupported', true],
  ])('warns for %s: %s', (persistence, shown) => {
    const wrapper = mount(PersistenceWarning, { props: { persistence } })
    expect(wrapper.find('[data-test="persistence-warning"]').exists()).toBe(shown)
  })
})
