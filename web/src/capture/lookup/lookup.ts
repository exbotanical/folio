import { ApiError } from '../../api/client'
import { getKeptCover, lookUpIsbn } from '../../api/generated/sdk.gen'

import type { IsbnSummary } from '../../api/generated/types.gen'

/** What an ISBN lookup returned: the record with its cover, no record, or no answer. */
export type Lookup =
  | { status: 'found'; summary: IsbnSummary; cover: File | null }
  | { status: 'missing' }
  | { status: 'unreachable' }

/** The photo types that a capture accepts, which a kept cover must have to become a photo. */
const PHOTO_TYPES = new Set(['image/jpeg', 'image/png', 'image/webp'])

/**
 * Looks `isbn` up through the capture listener, with the cover it keeps. A cover that does not
 * load, or has a type that a capture does not accept, is left out.
 */
export async function lookUp(isbn: string): Promise<Lookup> {
  let summary: IsbnSummary
  try {
    summary = (await lookUpIsbn({ path: { isbn }, throwOnError: true })).data
  } catch (error) {
    return error instanceof ApiError && error.status === 404
      ? { status: 'missing' }
      : { status: 'unreachable' }
  }
  return { status: 'found', summary, cover: await coverOf(summary) }
}

async function coverOf(summary: IsbnSummary): Promise<File | null> {
  const key = summary.cover
  if (key == null || key === '') {
    return null
  }
  const loaded = await getKeptCover({
    path: { key },
    parseAs: 'blob',
  }).catch(() => null)
  const blob = loaded?.data
  return blob instanceof Blob && PHOTO_TYPES.has(blob.type)
    ? new File([blob], `cover-${summary.isbn}`, { type: blob.type })
    : null
}
