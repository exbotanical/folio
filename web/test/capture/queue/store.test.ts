import { describe, expect, it } from 'vitest'

import { CaptureQueue } from '../../../src/capture/queue/queue'
import { IndexedDbCaptureStore } from '../../../src/capture/queue/store'
import { CAPTURES, committed } from '../../../src/capture/storage/database'
import { FakeCaptureServer, memoryDatabase, taken } from '../../support/capture'

/** Ids that sort before the ones asked for earlier, so the store's key order is not the queue's. */
function descendingIds(): () => string {
  let next = 10
  return () => {
    next -= 1
    return `00000000-0000-4000-8000-${String(next).padStart(12, '0')}`
  }
}

describe('IndexedDbCaptureStore', () => {
  it('keeps the queue, photos included, in the order taken across reopening the app', async () => {
    const database = await memoryDatabase()
    const server = new FakeCaptureServer()
    server.offline = true
    const before = new CaptureQueue(
      new IndexedDbCaptureStore(database),
      server.send,
      descendingIds(),
      () => 1_767_225_600_000,
    )
    const first = await before.enqueue(taken())
    await before.enqueue(taken(null))
    await before.drain()
    const after = new CaptureQueue(new IndexedDbCaptureStore(database), server.send)
    const stored = await after.list()
    server.offline = false
    await after.drain()
    expect({
      stored: stored.map(capture => [capture.uuid === first.uuid, capture.attempts]),
      bytes: [...new Uint8Array(stored[0]?.photos[0]?.bytes ?? new ArrayBuffer(0))],
      left: await after.list(),
    }).toEqual({
      stored: [
        [true, 1],
        [false, 0],
      ],
      bytes: [0xff, 0xd8, 0xff],
      left: [],
    })
  })

  it('skips a stored value that is no capture', async () => {
    const database = await memoryDatabase()
    const transaction = database.transaction(CAPTURES, 'readwrite')
    transaction.objectStore(CAPTURES).put({ uuid: 'broken' })
    await committed(transaction)
    expect(await new IndexedDbCaptureStore(database).all()).toEqual([])
  })
})
