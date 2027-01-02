import type { InjectionKey } from 'vue'

import { getAppearance, getThemeCss, setAppearance } from '../../api/generated/sdk.gen'

import type {
  AppearanceView,
  Appearance as ColorScheme,
  Mode,
  SelectionChange,
} from '../../api/generated/types.gen'

export const MODES: readonly { value: Mode; label: string }[] = [
  { value: 'system', label: 'Follow the system' },
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
]

/** The path of the theme's stylesheet, relative to the page's base. */
export const THEME_CSS = 'api/appearance/theme.css'

/** How often an open page reads the appearance again, so that a switch elsewhere reaches it. */
export const REFRESH_INTERVAL = 30_000

/** The operating system's colour preference, and its changes. */
export interface DarkPreference {
  readonly dark: boolean
  watch: (listener: (dark: boolean) => void) => () => void
}

/** The server's appearance: the selection with the themes, its change, and the stylesheet's tag. */
export interface AppearanceService {
  read: () => Promise<AppearanceView>
  save: (change: SelectionChange) => Promise<AppearanceView>
  /** The entity tag of the theme's stylesheet, which changes with the theme and its file. */
  version: () => Promise<string>
}

/** The appearance in effect and its setters. */
export interface Appearance {
  readonly view: AppearanceView | null
  readonly scheme: ColorScheme
  readonly error: unknown
  setMode: (mode: Mode) => Promise<void>
  setTheme: (theme: string) => Promise<void>
  refresh: () => Promise<void>
}

export const APPEARANCE: InjectionKey<Appearance> = Symbol('appearance')

/** Returns the scheme that applies: the chosen one, or the system's. */
export function resolveScheme(mode: Mode, prefersDark: boolean): ColorScheme {
  if (mode !== 'system') {
    return mode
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

/** The appearance through the server's API. */
export function apiAppearance(): AppearanceService {
  return {
    async read() {
      return (await getAppearance({ throwOnError: true })).data
    },
    async save(change) {
      return (await setAppearance({ body: change, throwOnError: true })).data
    },
    async version() {
      const { response } = await getThemeCss({ parseAs: 'text', throwOnError: true })
      return response.headers.get('etag') ?? ''
    },
  }
}

/** Links the theme's stylesheet in `head` at `version`, replacing the link of another version. */
export function linkStylesheet(head: HTMLElement, version: string): void {
  const id = 'folio-theme'
  const existing = head.querySelector<HTMLLinkElement>(`link#${id}`)
  const href = `${THEME_CSS}?v=${encodeURIComponent(version)}`
  if (existing?.getAttribute('href') === href) {
    return
  }
  const link = existing ?? head.ownerDocument.createElement('link')
  link.id = id
  link.rel = 'stylesheet'
  link.setAttribute('href', href)
  if (!existing) {
    head.append(link)
  }
}

export type { Appearance as ColorScheme, Mode } from '../../api/generated/types.gen'
