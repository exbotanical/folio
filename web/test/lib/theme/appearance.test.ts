import { afterEach, describe, expect, it, vi } from 'vitest'

import {
  browserStorage,
  resolveScheme,
  SCHEME_KEY,
  storedChoice,
  storedTheme,
  THEME_KEY,
} from '../../../src/lib/theme/appearance'

import type { ColorScheme, SchemeChoice, Theme } from '../../../src/lib/theme/appearance'

function storage(values: Record<string, string>): Pick<Storage, 'getItem'> {
  return { getItem: key => values[key] ?? null }
}

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('resolveScheme', () => {
  it.each<[SchemeChoice, boolean, ColorScheme]>([
    ['system', true, 'dark'],
    ['system', false, 'light'],
    ['light', true, 'light'],
    ['dark', false, 'dark'],
  ])('%s with a dark preference %s gives %s', (choice, dark, scheme) => {
    expect(resolveScheme(choice, dark)).toBe(scheme)
  })
})

describe('stored choices', () => {
  it.each<[Record<string, string>, SchemeChoice, Theme]>([
    [{}, 'system', 'studio'],
    [{ [SCHEME_KEY]: 'sepia', [THEME_KEY]: 'neon' }, 'system', 'studio'],
    [{ [SCHEME_KEY]: 'dark', [THEME_KEY]: 'liner_notes' }, 'dark', 'liner_notes'],
  ])('read %o as %s and %s', (values, choice, theme) => {
    expect([storedChoice(storage(values)), storedTheme(storage(values))]).toEqual([
      choice,
      theme,
    ])
  })
})

describe('browserStorage', () => {
  it('keeps nothing where the browser refuses access to its storage', () => {
    vi.stubGlobal('localStorage', undefined)
    Object.defineProperty(globalThis, 'localStorage', {
      configurable: true,
      get() {
        throw new DOMException('The operation is insecure.', 'SecurityError')
      },
    })
    const refused = browserStorage()
    refused.setItem(SCHEME_KEY, 'dark')
    expect(refused.getItem(SCHEME_KEY)).toBeNull()
  })
})
