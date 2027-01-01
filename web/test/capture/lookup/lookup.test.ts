import { describe, expect, it } from 'vitest'

import { lookUp } from '../../../src/capture/lookup/lookup'
import { failure, FakeApi, json } from '../../support/api'

import type { IsbnSummary } from '../../../src/api/generated/types.gen'

const KEY = 'a'.repeat(64)

const SUMMARY: IsbnSummary = {
  isbn: '9780195066340',
  title: 'The Decline of the West',
  subtitle: null,
  creators: ['Oswald Spengler'],
  publisher: 'Oxford University Press',
  year: 1991,
  cover: KEY,
}

function image(type: string): Response {
  return new Response(new Uint8Array([0xff, 0xd8, 0xff]), {
    headers: { 'content-type': type },
  })
}

describe('lookUp', () => {
  it.each<[string, string, null | string]>([
    ['keeps a JPEG cover as a photo', 'image/jpeg', 'image/jpeg'],
    ['leaves out a cover of a type that a capture refuses', 'image/gif', null],
  ])('%s', async (_, type, expected) => {
    new FakeApi()
      .on('GET', '/api/isbn/:isbn', () => json(SUMMARY))
      .on('GET', `/api/covers/${KEY}`, () => image(type))
      .install()
    const found = await lookUp('9780195066340')
    expect(
      found.status === 'found' ? [found.summary.title, found.cover?.type ?? null] : found,
    ).toEqual(['The Decline of the West', expected])
  })

  it('finds a record without a cover', async () => {
    new FakeApi()
      .on('GET', '/api/isbn/:isbn', () => json({ ...SUMMARY, cover: null }))
      .install()
    const found = await lookUp('9780195066340')
    expect(found.status === 'found' ? found.cover : found).toBeNull()
  })

  it.each<[string, () => Promise<Response> | Response, string]>([
    ['no record', () => failure(404), 'missing'],
    ['failed sources', () => failure(502), 'unreachable'],
    [
      'no connection',
      async () => {
        throw new TypeError('Failed to fetch')
      },
      'unreachable',
    ],
  ])('reports %s', async (_, answer, status) => {
    new FakeApi().on('GET', '/api/isbn/:isbn', answer).install()
    expect((await lookUp('9780195066340')).status).toBe(status)
  })
})
