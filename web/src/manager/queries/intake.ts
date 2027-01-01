import { useMutation, useQuery, useQueryCache } from '@pinia/colada'

import {
  addPhysicalEntry,
  applyIntakeEntry,
  getIntakeEntry,
  identifyIntakeEntry,
  listIntakeEntries,
  rejectIntakeEntry,
  scanInbox,
  updateIntakeDraft,
} from '../../api/generated/sdk.gen'

import type { Draft, PhysicalEntry } from '../../api/generated/types.gen'

const INTAKE = 'intake'

export function useIntakeEntries() {
  return useQuery({
    key: [INTAKE],
    query: async () => (await listIntakeEntries({ throwOnError: true })).data,
  })
}

export function useIntakeEntry(id: () => number) {
  return useQuery({
    key: () => [INTAKE, id()],
    query: async () =>
      (await getIntakeEntry({ path: { id: id() }, throwOnError: true })).data,
  })
}

/** A change to the intake queue, after which every intake query reloads. */
function useIntakeMutation<TVars, TData>(mutation: (vars: TVars) => Promise<TData>) {
  const cache = useQueryCache()
  return useMutation({
    mutation,
    onSettled: async () => cache.invalidateQueries({ key: [INTAKE] }),
  })
}

export function useScan() {
  return useIntakeMutation(async () => (await scanInbox({ throwOnError: true })).data)
}

export function useIdentify() {
  return useIntakeMutation(
    async (id: number) =>
      (await identifyIntakeEntry({ path: { id }, throwOnError: true })).data,
  )
}

export function useAddPhysical() {
  return useIntakeMutation(
    async (entry: PhysicalEntry) =>
      (await addPhysicalEntry({ body: entry, throwOnError: true })).data,
  )
}

export function useReject() {
  return useIntakeMutation(
    async (id: number) =>
      (await rejectIntakeEntry({ path: { id }, throwOnError: true })).data,
  )
}

/** Stores the draft and, when `apply` is set, files it. */
export function useSaveDraft() {
  return useIntakeMutation(
    async ({ id, draft, apply }: { id: number; draft: Draft; apply: boolean }) => {
      const saved = (
        await updateIntakeDraft({ path: { id }, body: draft, throwOnError: true })
      ).data
      const applied = apply
        ? (await applyIntakeEntry({ path: { id }, throwOnError: true })).data
        : null
      return { saved, applied }
    },
  )
}
