import { useMutation, useQuery, useQueryCache } from '@pinia/colada'

import {
  getIntake,
  getIntakeById,
  postIntakeByIdApply,
  postIntakeByIdIdentify,
  postIntakeByIdReject,
  postIntakePhysical,
  postIntakeScan,
  putIntakeByIdDraft,
} from '../../api/generated/sdk.gen'

import type { Draft, PhysicalEntry } from '../../api/generated/types.gen'

const INTAKE = 'intake'

export function useIntakeEntries() {
  return useQuery({
    key: [INTAKE],
    query: async () => (await getIntake({ throwOnError: true })).data,
  })
}

export function useIntakeEntry(id: () => number) {
  return useQuery({
    key: () => [INTAKE, id()],
    query: async () =>
      (await getIntakeById({ path: { id: id() }, throwOnError: true })).data,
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
  return useIntakeMutation(
    async () => (await postIntakeScan({ throwOnError: true })).data,
  )
}

export function useIdentify() {
  return useIntakeMutation(
    async (id: number) =>
      (await postIntakeByIdIdentify({ path: { id }, throwOnError: true })).data,
  )
}

export function useAddPhysical() {
  return useIntakeMutation(
    async (entry: PhysicalEntry) =>
      (await postIntakePhysical({ body: entry, throwOnError: true })).data,
  )
}

export function useReject() {
  return useIntakeMutation(
    async (id: number) =>
      (await postIntakeByIdReject({ path: { id }, throwOnError: true })).data,
  )
}

/** Stores the draft and, when `apply` is set, files it. */
export function useSaveDraft() {
  return useIntakeMutation(
    async ({ id, draft, apply }: { id: number; draft: Draft; apply: boolean }) => {
      const saved = (
        await putIntakeByIdDraft({ path: { id }, body: draft, throwOnError: true })
      ).data
      const applied = apply
        ? (await postIntakeByIdApply({ path: { id }, throwOnError: true })).data
        : null
      return { saved, applied }
    },
  )
}
