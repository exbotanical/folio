import { computed, onScopeDispose, reactive, ref, watchEffect } from 'vue'

import {
  resolveScheme,
  SCHEME_KEY,
  storedChoice,
  storedTheme,
  THEME_KEY,
} from './appearance'

import type { Appearance, DarkPreference, SchemeChoice, Theme } from './appearance'

/**
 * Sets the theme and the colour scheme on `root` from this browser's stored choices and the
 * system preference, which it follows while the choice is the system's; each setter stores its
 * choice in this browser.
 */
export function useAppearance(
  preference: DarkPreference,
  storage: Pick<Storage, 'getItem' | 'setItem'>,
  root: HTMLElement,
): Appearance {
  const theme = ref(storedTheme(storage))
  const choice = ref(storedChoice(storage))
  const prefersDark = ref(preference.dark)
  const unwatch = preference.watch(dark => {
    prefersDark.value = dark
  })
  onScopeDispose(unwatch)

  const scheme = computed(() => resolveScheme(choice.value, prefersDark.value))
  watchEffect(() => {
    root.dataset.theme = theme.value
    root.dataset.appearance = scheme.value
  })

  return reactive({
    theme,
    choice,
    scheme,
    setTheme(next: Theme) {
      storage.setItem(THEME_KEY, next)
      theme.value = next
    },
    setChoice(next: SchemeChoice) {
      storage.setItem(SCHEME_KEY, next)
      choice.value = next
    },
  })
}
