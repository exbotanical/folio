/** The interval of the uploads while captures wait. */
export const SYNC_INTERVAL_MS = 60_000

/** The window's events and timers that the sync schedule uses. */
export type SyncScope = Pick<
  Window,
  'addEventListener' | 'clearInterval' | 'removeEventListener' | 'setInterval'
>

/**
 * Runs `sync` now, whenever the browser comes back online, and every 60 seconds while
 * `hasPending` is true, all while the page is open; returns the function that stops it.
 */
export function startSync(
  scope: SyncScope,
  sync: () => Promise<void>,
  hasPending: () => boolean,
): () => void {
  const run = () => {
    void sync()
  }
  run()
  scope.addEventListener('online', run)
  const timer = scope.setInterval(() => {
    if (hasPending()) {
      run()
    }
  }, SYNC_INTERVAL_MS)
  return () => {
    scope.removeEventListener('online', run)
    scope.clearInterval(timer)
  }
}
