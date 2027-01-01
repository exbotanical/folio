import { useQuery } from '@pinia/colada'

import {
  getSettingsFields,
  getSettingsForms,
  getSettingsGenres,
} from '../../api/generated/sdk.gen'

// The settings come from the configuration file, which changes only when the server restarts.
const STALE_TIME = 10 * 60 * 1000

export function useFieldSettings() {
  return useQuery({
    key: ['settings', 'fields'],
    staleTime: STALE_TIME,
    query: async () => (await getSettingsFields({ throwOnError: true })).data,
  })
}

export function useGenreSettings() {
  return useQuery({
    key: ['settings', 'genres'],
    staleTime: STALE_TIME,
    query: async () => (await getSettingsGenres({ throwOnError: true })).data,
  })
}

export function useFormSettings() {
  return useQuery({
    key: ['settings', 'forms'],
    staleTime: STALE_TIME,
    query: async () => (await getSettingsForms({ throwOnError: true })).data,
  })
}
