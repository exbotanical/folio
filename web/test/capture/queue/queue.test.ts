import { describe, expect, it } from 'vitest'

import { CaptureQueue } from '../../../src/capture/queue/queue'
import { MemoryCaptureStore } from '../../../src/capture/queue/store'
import {
  FakeCaptureServer,
  sequentialIds,
  steppingClock,
  taken,
} from '../../support/capture'

function queue() {
  const store = new MemoryCaptureStore()
  const server = new FakeCaptureServer()
  return {
    store,
    server,
    queue: new CaptureQueue(store, server.send, sequentialIds(), steppingClock()),
  }
}

describe('CaptureQueue', () => {
  it('keeps each capture under its own UUID, oldest first', async () => {
    const { queue: captures } = queue()
    const first = await captures.enqueue(taken('9780195066340'))
    const second = await captures.enqueue(taken(null))
    const listed = await captures.list()
    expect({
      uuids: listed.map(capture => capture.uuid),
      distinct: first.uuid !== second.uuid,
      state: listed.map(({ attempts, lastError, refused }) => ({
        attempts,
        lastError,
        refused,
      })),
    }).toEqual({
      uuids: [first.uuid, second.uuid],
      distinct: true,
      state: [
        { attempts: 0, lastError: null, refused: false },
        { attempts: 0, lastError: null, refused: false },
      ],
    })
  })

  it('gives each capture a later time than the one before when the clock repeats or moves back', async () => {
    const readings = [1000, 1000, 999, 2000]
    const captures = new CaptureQueue(
      new MemoryCaptureStore(),
      new FakeCaptureServer().send,
      sequentialIds(),
      () => readings.shift() ?? 0,
    )
    const times: number[] = []
    while (readings.length > 0) {
      times.push((await captures.enqueue(taken())).createdAt)
    }
    expect(times).toEqual([1000, 1001, 1002, 2000])
  })

  it('removes each capture that the server acknowledges', async () => {
    const { queue: captures, server } = queue()
    await captures.enqueue(taken())
    await captures.enqueue(taken(null))
    const result = await captures.drain()
    expect({
      result,
      pending: (await captures.list()).length,
      recorded: server.recorded.size,
    }).toEqual({
      result: { sent: 2, failure: null },
      pending: 0,
      recorded: 2,
    })
  })

  it('keeps the captures while offline and sends them at the next pass', async () => {
    const { queue: captures, server } = queue()
    server.offline = true
    await captures.enqueue(taken())
    await captures.enqueue(taken(null))
    const offline = await captures.drain()
    const waiting = await captures.list()
    server.offline = false
    const online = await captures.drain()
    expect({
      offline: [offline.sent, offline.failure !== null],
      attempts: waiting.map(capture => capture.attempts),
      online,
      pending: (await captures.list()).length,
    }).toEqual({
      offline: [0, true],
      attempts: [1, 0],
      online: { sent: 2, failure: null },
      pending: 0,
    })
  })

  it('resends a capture whose acknowledgement was lost, which the server records once', async () => {
    const { queue: captures, server } = queue()
    const capture = await captures.enqueue(taken())
    server.dropResponses = true
    await captures.drain()
    server.dropResponses = false
    await captures.drain()
    expect({
      uploads: server.uploads,
      recorded: [...server.recorded.keys()],
      pending: (await captures.list()).length,
    }).toEqual({ uploads: 2, recorded: [capture.uuid], pending: 0 })
  })

  it('keeps a refused capture with its error, sends the rest, and does not resend it', async () => {
    const { queue: captures, server } = queue()
    const refused = await captures.enqueue(taken())
    server.refuse = 422
    await captures.drain()
    server.refuse = null
    await captures.enqueue(taken(null))
    const result = await captures.drain()
    const [left] = await captures.list()
    expect({
      result,
      left: [left?.uuid, left?.refused, left?.lastError !== null],
      uploads: server.uploads,
    }).toEqual({
      result: { sent: 1, failure: null },
      left: [refused.uuid, true, true],
      uploads: 2,
    })
  })

  it('discards a capture', async () => {
    const { queue: captures } = queue()
    const capture = await captures.enqueue(taken())
    await captures.discard(capture.uuid)
    expect(await captures.list()).toEqual([])
  })

  it('answers a drain during a pass with that pass', async () => {
    const { queue: captures, server } = queue()
    await captures.enqueue(taken())
    const [first, second] = await Promise.all([captures.drain(), captures.drain()])
    expect({ first, second, uploads: server.uploads }).toEqual({
      first: { sent: 1, failure: null },
      second: { sent: 1, failure: null },
      uploads: 1,
    })
  })

  it('treats an error without a status as a failure to retry', async () => {
    const { store, queue: captures } = queue()
    const failing = new CaptureQueue(store, async () => {
      throw new Error('disk full')
    })
    await captures.enqueue(taken())
    const result = await failing.drain()
    const [left] = await captures.list()
    expect([result.sent, result.failure !== null, left?.refused]).toEqual([
      0,
      true,
      false,
    ])
  })
})
