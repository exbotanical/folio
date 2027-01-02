import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, nextTick } from 'vue'

import { REFRESH_INTERVAL } from '../../../src/lib/theme/appearance'
import { useAppearance, useSystemAppearance } from '../../../src/lib/theme/useAppearance'

import type {
  AppearanceView,
  SelectionChange,
} from '../../../src/api/generated/types.gen'
import type {
  Appearance,
  AppearanceService,
  DarkPreference,
} from '../../../src/lib/theme/appearance'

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

/** The server's appearance in memory: a selection that a save changes and a stylesheet tag. */
class FakeService implements AppearanceService {
  view: AppearanceView = { theme: 'default', mode: 'system', themes: [] }
  tag = '"1"'
  reads = 0
  failing = false

  async read(): Promise<AppearanceView> {
    this.reads += 1
    if (this.failing) {
      throw new Error('unreachable')
    }
    return this.view
  }

  async save(change: SelectionChange): Promise<AppearanceView> {
    this.view = {
      ...this.view,
      theme: change.theme ?? this.view.theme,
      mode: change.mode ?? this.view.mode,
    }
    return this.view
  }

  async version(): Promise<string> {
    return this.tag
  }
}

function nothing(): null {
  return null
}

async function themed(preference: FakePreference, service = new FakeService()) {
  const root = document.createElement('div')
  const head = document.createElement('head')
  const events = new EventTarget()
  const target = {
    root,
    head,
    window: {
      addEventListener: events.addEventListener.bind(events),
      removeEventListener: events.removeEventListener.bind(events),
    },
  }
  let appearance: Appearance | undefined
  const wrapper = mount(
    defineComponent({
      setup() {
        appearance = useAppearance(preference, service, target)
        return nothing
      },
    }),
  )
  await flushPromises()
  if (!appearance) {
    throw new Error('the appearance was expected to be set up')
  }
  return { root, head, events, service, appearance, wrapper }
}

function href(head: HTMLElement): null | string | undefined {
  return head.querySelector('link')?.getAttribute('href')
}

afterEach(() => {
  vi.useRealTimers()
})

describe('useAppearance', () => {
  it('follows the system in the system mode and links the stylesheet', async () => {
    const preference = new FakePreference(true)
    const { root, head } = await themed(preference)
    const before = root.dataset.appearance
    preference.change(false)
    await nextTick()
    expect([before, root.dataset.appearance, href(head)]).toEqual([
      'dark',
      'light',
      `api/appearance/theme.css?v=${encodeURIComponent('"1"')}`,
    ])
  })

  it('keeps a chosen mode over the system and saves each choice', async () => {
    const preference = new FakePreference(false)
    const { root, service, appearance } = await themed(preference)
    await appearance.setMode('dark')
    await appearance.setTheme('night')
    preference.change(false)
    await nextTick()
    expect([root.dataset.appearance, service.view.theme, appearance.view?.mode]).toEqual([
      'dark',
      'night',
      'dark',
    ])
  })

  it('reads the appearance again on focus and on the timer and relinks a changed stylesheet', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
    const { head, events, service, appearance } = await themed(new FakePreference(false))
    service.view = { ...service.view, mode: 'dark' }
    service.tag = '"2"'
    events.dispatchEvent(new Event('focus'))
    await flushPromises()
    const focused = [
      service.reads,
      appearance.view?.mode,
      href(head)?.endsWith('%222%22'),
    ]
    vi.advanceTimersByTime(REFRESH_INTERVAL)
    await flushPromises()
    expect([focused, service.reads]).toEqual([[2, 'dark', true], 3])
  })

  it('keeps the error of a read that fails and the last appearance', async () => {
    const service = new FakeService()
    const { appearance } = await themed(new FakePreference(false), service)
    service.failing = true
    await appearance.refresh()
    expect([appearance.error instanceof Error, appearance.view?.theme]).toEqual([
      true,
      'default',
    ])
  })
})

describe('useSystemAppearance', () => {
  it('follows the system preference', async () => {
    const preference = new FakePreference(true)
    const root = document.createElement('div')
    mount(
      defineComponent({
        setup() {
          useSystemAppearance(preference, root)
          return nothing
        },
      }),
    )
    const before = root.dataset.appearance
    preference.change(false)
    await nextTick()
    expect([before, root.dataset.appearance]).toEqual(['dark', 'light'])
  })
})
