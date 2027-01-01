import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { startSync, SYNC_INTERVAL_MS } from '../../../src/capture/queue/sync'

beforeEach(() => {
  vi.useFakeTimers()
})

afterEach(() => {
  vi.useRealTimers()
})

function schedule(pending: () => boolean) {
  const scope = new EventTarget()
  const runs: string[] = []
  let reason = 'launch'
  const stop = startSync(
    Object.assign(scope, { setInterval, clearInterval }),
    async () => {
      runs.push(reason)
    },
    pending,
  )
  return {
    runs,
    stop,
    online: () => {
      reason = 'online'
      scope.dispatchEvent(new Event('online'))
    },
    tick: () => {
      reason = 'timer'
      vi.advanceTimersByTime(SYNC_INTERVAL_MS)
    },
  }
}

describe('startSync', () => {
  it('syncs at launch, when the browser comes online, and every minute while captures wait', () => {
    let pending = true
    const { runs, online, tick } = schedule(() => pending)
    online()
    tick()
    pending = false
    tick()
    expect(runs).toEqual(['launch', 'online', 'timer'])
  })

  it('stops syncing when stopped', () => {
    const { runs, online, tick, stop } = schedule(() => true)
    stop()
    online()
    tick()
    expect(runs).toEqual(['launch'])
  })
})
