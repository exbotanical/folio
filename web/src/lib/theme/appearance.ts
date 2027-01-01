import type { InjectionKey } from 'vue'

export type Theme = 'instrument_panel' | 'liner_notes' | 'studio'
export type ColorScheme = 'dark' | 'light'
/** The appearance that a person chose: the system's, or light or dark whatever it is. */
export type SchemeChoice = 'system' | ColorScheme

export const THEMES: readonly { value: Theme; label: string }[] = [
  { value: 'studio', label: 'Studio' },
  { value: 'liner_notes', label: 'Liner notes' },
  { value: 'instrument_panel', label: 'Instrument panel' },
]

export const SCHEMES: readonly { value: SchemeChoice; label: string }[] = [
  { value: 'system', label: 'Follow the system' },
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
]

export const DEFAULT_THEME: Theme = 'studio'

/** The local-storage keys of this browser's choices. */
export const SCHEME_KEY = 'folio.appearance'
export const THEME_KEY = 'folio.theme'

/** The operating system's colour preference, and its changes. */
export interface DarkPreference {
  readonly dark: boolean
  watch: (listener: (dark: boolean) => void) => () => void
}

/** This browser's appearance choices, and their setters. */
export interface Appearance {
  readonly theme: Theme
  readonly choice: SchemeChoice
  readonly scheme: ColorScheme
  setTheme: (theme: Theme) => void
  setChoice: (choice: SchemeChoice) => void
}

export const APPEARANCE: InjectionKey<Appearance> = Symbol('appearance')

/** Returns this browser's stored appearance choice, or the system's without one. */
export function storedChoice(storage: Pick<Storage, 'getItem'>): SchemeChoice {
  const value = storage.getItem(SCHEME_KEY)
  return SCHEMES.find(option => option.value === value)?.value ?? 'system'
}

/** Returns this browser's stored theme, or the default without one. */
export function storedTheme(storage: Pick<Storage, 'getItem'>): Theme {
  const value = storage.getItem(THEME_KEY)
  return THEMES.find(option => option.value === value)?.value ?? DEFAULT_THEME
}

/** Returns the scheme that applies: the chosen one, or the system's. */
export function resolveScheme(choice: SchemeChoice, prefersDark: boolean): ColorScheme {
  if (choice !== 'system') {
    return choice
  }
  return prefersDark ? 'dark' : 'light'
}

export function systemDarkPreference(): DarkPreference {
  const query = globalThis.matchMedia('(prefers-color-scheme: dark)')
  return {
    get dark() {
      return query.matches
    },
    watch(listener) {
      const changed = (event: MediaQueryListEvent): void => {
        listener(event.matches)
      }
      query.addEventListener('change', changed)
      return () => {
        query.removeEventListener('change', changed)
      }
    },
  }
}

/**
 * The browser's local storage, or storage that keeps nothing where the browser refuses access
 * to it, as with every site's data blocked.
 */
export function browserStorage(): Pick<Storage, 'getItem' | 'setItem'> {
  try {
    return globalThis.localStorage
  } catch {
    return { getItem: () => null, setItem: () => undefined }
  }
}
