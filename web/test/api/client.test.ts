import { afterEach, describe, expect, it } from 'vitest'

import {
  ApiError,
  basePath,
  configureClient,
  errorText,
  messageOf,
  NO_RESPONSE,
} from '../../src/api/client'
import { client } from '../../src/api/generated/client.gen'
import { listIntakeEntries } from '../../src/api/generated/sdk.gen'
import { failure, FakeApi, ORIGIN } from '../support/api'

describe('ApiError', () => {
  it.each([
    [NO_RESPONSE, true],
    [408, true],
    [429, true],
    [500, true],
    [503, true],
    [400, false],
    [415, false],
    [422, false],
  ])('status %i is retryable: %s', (status, expected) => {
    expect(new ApiError(status, 'x').retryable).toBe(expected)
  })
})

describe('errorText', () => {
  it.each([
    [{ error: 'the draft is not valid' }, 'the draft is not valid'],
    [{ error: 3 }, 'fallback'],
    ['text', 'fallback'],
    [null, 'fallback'],
  ])('reads %j', (body, expected) => {
    expect(errorText(body, 'fallback')).toBe(expected)
  })

  it('shows a thrown value that is no error as text', () => {
    expect([messageOf(new Error('boom')), messageOf('plain')]).toEqual(['boom', 'plain'])
  })
})

describe('basePath', () => {
  afterEach(() => {
    document.querySelector('base')?.remove()
  })

  it.each([
    [null, '/'],
    ['/folio/', '/folio/'],
    ['/apps/folio/', '/apps/folio/'],
  ])(
    'is the path of the base element %s, under which the client sends',
    (href, expected) => {
      if (href !== null) {
        const base = document.createElement('base')
        base.href = href
        document.head.append(base)
      }
      configureClient()
      const url = client.buildUrl({ ...client.getConfig(), url: '/api/intake' })
      expect([basePath(), url]).toEqual([expected, `${expected}api/intake`])
    },
  )
})

describe('configureClient', () => {
  it('raises an ApiError with the response status', async () => {
    new FakeApi().on('GET', '/api/intake', () => failure(503)).install()
    const error: unknown = await listIntakeEntries({ throwOnError: true }).catch(
      (error_: unknown) => error_,
    )
    expect(error instanceof ApiError ? error.status : null).toBe(503)
  })

  it('raises an ApiError without a status for a request that gets no response', async () => {
    new FakeApi().install()
    client.setConfig({
      baseUrl: ORIGIN,
      fetch: async () => {
        throw new TypeError('Failed to fetch')
      },
    })
    const error: unknown = await listIntakeEntries({ throwOnError: true }).catch(
      (error_: unknown) => error_,
    )
    expect(error instanceof ApiError ? [error.status, error.retryable] : null).toEqual([
      NO_RESPONSE,
      true,
    ])
  })
})
