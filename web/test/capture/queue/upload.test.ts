import { describe, expect, it } from 'vitest'

import { ApiError } from '../../../src/api/client'
import { uploadCapture } from '../../../src/capture/queue/upload'
import { failure, FakeApi, json } from '../../support/api'
import { taken } from '../../support/capture'

import type { QueuedCapture } from '../../../src/capture/queue/queue'

const CAPTURE: QueuedCapture = {
  ...taken(),
  details: {
    title: 'The Decline of the West',
    subtitle: null,
    creators: ['Oswald Spengler'],
    publisher: null,
    year: 1991,
  },
  uuid: '5f0c2b8e-7d1a-4c3e-9b2f-0a1b2c3d4e5f',
  createdAt: 0,
  attempts: 0,
  lastError: null,
  refused: false,
}

describe('uploadCapture', () => {
  it('sends the fields and details as the capture part and each photo as a photo part', async () => {
    const api = new FakeApi()
      .on('POST', '/api/captures', () => json({ uuid: CAPTURE.uuid, entry: 4 }))
      .install()
    await uploadCapture(CAPTURE)
    const [body] = api.bodies('POST', '/api/captures')
    const form = body instanceof FormData ? body : new FormData()
    const photos = form
      .getAll('photo')
      .flatMap(photo => (photo instanceof Blob ? [photo] : []))
    const part = form.get('capture')
    const capture: unknown = typeof part === 'string' ? JSON.parse(part) : null
    expect({
      capture,
      photos: await Promise.all(
        photos.map(async photo => [
          photo.type,
          [...new Uint8Array(await photo.arrayBuffer())],
        ]),
      ),
    }).toEqual({
      capture: {
        uuid: CAPTURE.uuid,
        isbn: '9780195066340',
        fields: { condition: 'fine' },
        notes: null,
        title: 'The Decline of the West',
        subtitle: null,
        creators: ['Oswald Spengler'],
        publisher: null,
        year: 1991,
      },
      photos: [['image/jpeg', [0xff, 0xd8, 0xff]]],
    })
  })

  it('raises the status of a refused upload', async () => {
    new FakeApi().on('POST', '/api/captures', () => failure(415)).install()
    const error: unknown = await uploadCapture(CAPTURE).catch((error_: unknown) => error_)
    expect(error instanceof ApiError ? error.status : null).toBe(415)
  })
})
