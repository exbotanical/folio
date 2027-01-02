import { useMutation, useQuery, useQueryCache } from '@pinia/colada'

import {
  applyBulkChange,
  deleteItem,
  deleteWork,
  getLastBulkChange,
  getLibraryTree,
  getWorkPage,
  getWorkRevision,
  lendItem,
  listLibraryWorks,
  listLocations,
  openItem,
  previewBulkChange,
  returnLoan,
  reviseWork,
  undoBulkChange,
  updateWork,
} from '../../api/generated/sdk.gen'
import { worksQuery } from '../../lib/library/shelf'

import type {
  Axis,
  BulkChange,
  LendRequest,
  Reading,
  Work,
  WorkRevision,
  WorkView,
} from '../../api/generated/types.gen'
import type { Filters, ShelfState } from '../../lib/library/shelf'

// The keys of the catalogue queries; a change to the catalogue reloads every one.
const LIBRARY = 'library'
const WORK = 'work'
const BULK = 'bulk'

export function useLibraryWorks(state: () => ShelfState) {
  return useQuery({
    key: () => [LIBRARY, 'works', worksQuery(state())],
    // Another node, filter, or sort keeps the previous rows until its own arrive, so that the
    // page keeps its height and its scroll position.
    placeholderData: previous => previous,
    query: async () =>
      (await listLibraryWorks({ query: worksQuery(state()), throwOnError: true })).data,
  })
}

export function useLibraryTree(axis: () => Axis, filters: () => Filters) {
  return useQuery({
    key: () => [LIBRARY, 'tree', axis(), filters()],
    placeholderData: previous => previous,
    query: async () =>
      (
        await getLibraryTree({
          path: { axis: axis() },
          query: filters(),
          throwOnError: true,
        })
      ).data,
  })
}

export function useLocations() {
  return useQuery({
    key: [LIBRARY, 'locations'],
    query: async () => (await listLocations({ throwOnError: true })).data,
  })
}

export function useWorkPage(id: () => number) {
  return useQuery({
    key: () => [WORK, id()],
    query: async () =>
      (await getWorkPage({ path: { id: id() }, throwOnError: true })).data,
  })
}

/** Loads the work's drafts for the editor. */
export function useLoadRevision() {
  return useMutation({
    mutation: async (id: number) =>
      (await getWorkRevision({ path: { id }, throwOnError: true })).data,
  })
}

export function useLastBulkChange() {
  return useQuery({
    key: [BULK, 'last'],
    // 404 Not Found is the state without a recorded bulk change.
    query: async () => {
      const { data, error, response } = await getLastBulkChange()
      if (error !== undefined && response?.status !== 404) {
        throw error
      }
      return data ?? null
    },
  })
}

/** A change to the catalogue, after which every library, work, and bulk query reloads. */
function useCatalogueMutation<TVars, TData>(mutation: (vars: TVars) => Promise<TData>) {
  const cache = useQueryCache()
  return useMutation({
    mutation,
    onSettled: async () => {
      await Promise.all(
        [LIBRARY, WORK, BULK].map(async key => cache.invalidateQueries({ key: [key] })),
      )
    },
  })
}

/** The values of the stored work that its update replaces. */
export function workOf(view: WorkView): Work {
  return {
    preferred_title: view.preferred_title,
    original_language: view.original_language ?? null,
    first_published: view.first_published ?? null,
    work_type: view.work_type,
    form: view.form ?? null,
    notes: view.notes ?? null,
    fields: view.fields ?? {},
    reading: view.reading ?? { status: 'not_read' },
    titles: view.titles ?? [],
    contributions: view.contributions ?? [],
    relations: view.relations ?? [],
  }
}

export function useSetReading() {
  return useCatalogueMutation(
    async ({ work, reading }: { work: WorkView; reading: Reading }) =>
      (
        await updateWork({
          path: { id: work.id },
          body: { ...workOf(work), reading },
          throwOnError: true,
        })
      ).data,
  )
}

export function useSaveRevision() {
  return useCatalogueMutation(
    async ({ id, revision }: { id: number; revision: WorkRevision }) =>
      (await reviseWork({ path: { id }, body: revision, throwOnError: true })).data,
  )
}

export function useLend() {
  return useCatalogueMutation(
    async ({ item, loan }: { item: string; loan: LendRequest }) =>
      (await lendItem({ path: { item }, body: loan, throwOnError: true })).data,
  )
}

export function useReturn() {
  return useCatalogueMutation(
    async ({ loan, date }: { loan: number; date: string }) =>
      (
        await returnLoan({
          path: { id: loan },
          body: { returned_at: date },
          throwOnError: true,
        })
      ).data,
  )
}

/** Deletes the work with its editions and items, and moves its files to the Trash. */
export function useDeleteWork() {
  return useCatalogueMutation(async (id: number) => {
    await deleteWork({ path: { id }, throwOnError: true })
  })
}

/** Deletes one item, and moves its file to the Trash. */
export function useDeleteItem() {
  return useCatalogueMutation(async (item: string) => {
    await deleteItem({ path: { item }, throwOnError: true })
  })
}

/** Asks the server to open the item's file in the desktop's default application. */
export function useOpenItem() {
  return useMutation({
    mutation: async (item: string) => {
      await openItem({ path: { item }, throwOnError: true })
    },
  })
}

export function useBulkPreview() {
  return useMutation({
    mutation: async (change: BulkChange) =>
      (await previewBulkChange({ body: change, throwOnError: true })).data,
  })
}

export function useBulkApply() {
  return useCatalogueMutation(
    async (change: BulkChange) =>
      (await applyBulkChange({ body: change, throwOnError: true })).data,
  )
}

export function useBulkUndo() {
  return useCatalogueMutation(
    async () => (await undoBulkChange({ throwOnError: true })).data,
  )
}
