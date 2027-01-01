import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import { defineComponent, nextTick } from 'vue'

import { SCHEME_KEY, THEME_KEY } from '../../../src/lib/theme/appearance'
import { useAppearance } from '../../../src/lib/theme/useAppearance'

import type { Appearance, DarkPreference } from '../../../src/lib/theme/appearance'

class FakePreference implements DarkPreference {
  dark: boolean
  private readonly listeners = new Set<(dark: boolean) => void>()

  constructor(dark: boolean) {
    this.dark = dark
  }

  watch(listener: (dark: boolean) => void): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  change(dark: boolean): void {
    this.dark = dark
    for (const listener of this.listeners) {
      listener(dark)
    }
  }
}

class MapStorage {
  readonly items = new Map<string, string>()

  getItem(key: string): null | string {
    return this.items.get(key) ?? null
  }

  setItem(key: string, value: string): void {
    this.items.set(key, value)
  }
}

function nothing(): null {
  return null
}

function themed(preference: FakePreference, storage = new MapStorage()) {
  const root = document.createElement('div')
  let appearance: Appearance | undefined
  mount(
    defineComponent({
      setup() {
        appearance = useAppearance(preference, storage, root)
        return nothing
      },
    }),
  )
  if (!appearance) {
    throw new Error('the appearance was expected to be set up')
  }
  return { root, storage, appearance }
}

function applied(root: HTMLElement): [string | undefined, string | undefined] {
  return [root.dataset.theme, root.dataset.appearance]
}

describe('useAppearance', () => {
  it('applies Studio in the system appearance and follows the system', async () => {
    const preference = new FakePreference(true)
    const { root } = themed(preference)
    const before = applied(root)
    preference.change(false)
    await nextTick()
    expect([before, applied(root)]).toEqual([
      ['studio', 'dark'],
      ['studio', 'light'],
    ])
  })

  it('keeps a stored choice over the system', async () => {
    const preference = new FakePreference(false)
    const storage = new MapStorage()
    storage.setItem(SCHEME_KEY, 'dark')
    storage.setItem(THEME_KEY, 'instrument_panel')
    const { root } = themed(preference, storage)
    preference.change(true)
    preference.change(false)
    await nextTick()
    expect(applied(root)).toEqual(['instrument_panel', 'dark'])
  })

  it('stores each choice in the browser and applies it', async () => {
    const { root, storage, appearance } = themed(new FakePreference(false))
    appearance.setTheme('liner_notes')
    appearance.setChoice('dark')
    await nextTick()
    expect({
      applied: applied(root),
      stored: [storage.items.get(THEME_KEY), storage.items.get(SCHEME_KEY)],
      state: [appearance.theme, appearance.choice, appearance.scheme],
    }).toEqual({
      applied: ['liner_notes', 'dark'],
      stored: ['liner_notes', 'dark'],
      state: ['liner_notes', 'dark', 'dark'],
    })
  })
})
