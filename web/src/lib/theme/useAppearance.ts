import { computed, onScopeDispose, reactive, ref, watchEffect } from 'vue'

import { linkStylesheet, REFRESH_INTERVAL, resolveScheme } from './appearance'

import type { AppearanceView, Mode, SelectionChange } from '../../api/generated/types.gen'
import type { Appearance, AppearanceService, DarkPreference } from './appearance'

/** Where the appearance applies: the root element, the head that links the stylesheet, and the window whose focus reads it again. */
export interface AppearanceTarget {
  root: HTMLElement
  head: HTMLElement
  window: Pick<Window, 'addEventListener' | 'removeEventListener'>
}

/**
 * Sets `data-appearance` on the root from the server's mode and the system preference, and links
 * the theme's stylesheet; reads the appearance again when the window gains focus and every
 * `REFRESH_INTERVAL`, and links the stylesheet again when its version changes.
 */
export function useAppearance(
  preference: DarkPreference,
  service: AppearanceService,
  target: AppearanceTarget,
): Appearance {
  const view = ref<AppearanceView | null>(null)
  const error = ref<unknown>(null)
  const prefersDark = ref(preference.dark)
  onScopeDispose(
    preference.watch(dark => {
      prefersDark.value = dark
    }),
  )
  const scheme = computed(() =>
    resolveScheme(view.value?.mode ?? 'system', prefersDark.value),
  )
  watchEffect(() => {
    target.root.dataset.appearance = scheme.value
  })

  async function load(read: () => Promise<AppearanceView>): Promise<void> {
    try {
      view.value = await read()
      linkStylesheet(target.head, await service.version())
      error.value = null
    } catch (error_: unknown) {
      error.value = error_
    }
  }

  const refresh = async (): Promise<void> => load(async () => service.read())
  const save = async (change: SelectionChange): Promise<void> =>
    load(async () => service.save(change))

  const focused = (): void => {
    void refresh()
  }
  target.window.addEventListener('focus', focused)
  const timer = setInterval(focused, REFRESH_INTERVAL)
  onScopeDispose(() => {
    target.window.removeEventListener('focus', focused)
    clearInterval(timer)
  })
  void refresh()

  return reactive({
    view,
    scheme,
    error,
    refresh,
    async setMode(mode: Mode) {
      await save({ mode })
    },
    async setTheme(theme: string) {
      await save({ theme })
    },
  })
}

/** Sets `data-appearance` on the root from the system preference alone, as the capture app does. */
export function useSystemAppearance(preference: DarkPreference, root: HTMLElement): void {
  const prefersDark = ref(preference.dark)
  onScopeDispose(
    preference.watch(dark => {
      prefersDark.value = dark
    }),
  )
  watchEffect(() => {
    root.dataset.appearance = resolveScheme('system', prefersDark.value)
  })
}
