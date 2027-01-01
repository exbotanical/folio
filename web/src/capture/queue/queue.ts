import { ApiError, messageOf } from '../../api/client'

import type { CaptureDetails } from '../../api/generated/types.gen'
import type { FieldValue } from '../../lib/fields/values'

export type PhotoKind = 'cover' | 'title_page'

/** A photo as the queue stores it: its image type and its bytes. */
export interface PhotoData {
  kind: PhotoKind
  type: string
  bytes: ArrayBuffer
}

/** What a person records for one copy. */
export interface NewCapture {
  isbn: null | string
  fields: Record<string, FieldValue>
  notes: null | string
  /** The bibliographic values that the ISBN lookup filled or the person typed. */
  details: CaptureDetails
  photos: PhotoData[]
}

/** A capture that waits for the server's acknowledgement. */
export interface QueuedCapture extends NewCapture {
  /** The key that makes a resend of the capture a no-op on the server. */
  uuid: string
  /** Milliseconds since the Unix epoch. */
  createdAt: number
  attempts: number
  lastError: null | string
  /** Whether the server refused the capture, which is then not sent again. */
  refused: boolean
}

/** Where the queue keeps its captures. */
export interface CaptureStore {
  all: () => Promise<QueuedCapture[]>
  put: (capture: QueuedCapture) => Promise<void>
  delete: (uuid: string) => Promise<void>
}

/** Sends a capture to the server, resolving once the server acknowledges it. */
export type SendCapture = (capture: QueuedCapture) => Promise<void>

/** What one pass over the queue did. */
export interface DrainResult {
  sent: number
  /** The error of the send that stopped the pass, which is retried at the next pass. */
  failure: null | string
}

/**
 * The captures that the server has not acknowledged, in the order they were taken. A capture
 * leaves the queue only when the server acknowledges it.
 */
export class CaptureQueue {
  private draining: null | Promise<DrainResult> = null
  private lastCreatedAt = 0

  constructor(
    private readonly store: CaptureStore,
    private readonly send: SendCapture,
    private readonly newId: () => string = () => crypto.randomUUID(),
    private readonly now: () => number = Date.now,
  ) {}

  async enqueue(capture: NewCapture): Promise<QueuedCapture> {
    // The clock can read the same millisecond twice or move back, and the store returns equal
    // times in UUID order, so each capture's time is later than the one before it.
    this.lastCreatedAt = Math.max(this.now(), this.lastCreatedAt + 1)
    const queued: QueuedCapture = {
      ...capture,
      uuid: this.newId(),
      createdAt: this.lastCreatedAt,
      attempts: 0,
      lastError: null,
      refused: false,
    }
    await this.store.put(queued)
    return queued
  }

  async list(): Promise<QueuedCapture[]> {
    const captures = await this.store.all()
    return captures.sort((a, b) => a.createdAt - b.createdAt)
  }

  async discard(uuid: string): Promise<void> {
    await this.store.delete(uuid)
  }

  /**
   * Sends each capture that the server has not refused, oldest first. A send that fails for a
   * reason that can pass, such as no connection, stops the pass; a refused capture stays in
   * the queue with the server's error. A call during a pass returns that pass.
   */
  async drain(): Promise<DrainResult> {
    this.draining ??= this.pass().finally(() => {
      this.draining = null
    })
    return this.draining
  }

  private async pass(): Promise<DrainResult> {
    let sent = 0
    for (const capture of await this.list()) {
      if (capture.refused) {
        continue
      }
      try {
        await this.send(capture)
      } catch (error) {
        const refused = error instanceof ApiError && !error.retryable
        await this.store.put({
          ...capture,
          attempts: capture.attempts + 1,
          lastError: messageOf(error),
          refused,
        })
        if (refused) {
          continue
        }
        return { sent, failure: messageOf(error) }
      }
      await this.store.delete(capture.uuid)
      sent += 1
    }
    return { sent, failure: null }
  }
}
