/** The cache of the app shell; a new name replaces the cache of an older worker. */
export const SHELL_CACHE = 'folio-capture-shell-v1'

/** The files of the shell that the build does not hash, relative to the app's base. */
export const STATIC_FILES = ['./', 'manifest.webmanifest', 'icon-192.png', 'icon-512.png']

/** How the worker answers a request. */
export type Strategy = 'cache-first' | 'network-first' | 'network-only'

const ASSET = /(?:href|src)="(?:\.\/)?(assets\/[^"]+)"/g

/**
 * The files that the shell's page loads from `assets/`, which the build names by content,
 * relative to the app's base.
 */
export function shellAssets(html: string): string[] {
  return [
    ...new Set(
      [...html.matchAll(ASSET)].flatMap(([, path]) => (path === undefined ? [] : [path])),
    ),
  ]
}

/**
 * How to answer a request to `url` from the app at `base`: content-hashed files from the cache
 * first, the other files of the shell from the network first so that a new release arrives, and
 * the API, the health check, and every URL outside the app from the network only.
 */
export function strategyFor(method: string, url: URL, base: URL): Strategy {
  if (
    method !== 'GET' ||
    url.origin !== base.origin ||
    !url.pathname.startsWith(base.pathname)
  ) {
    return 'network-only'
  }
  const path = url.pathname.slice(base.pathname.length)
  if (path.startsWith('api/') || path === 'health') {
    return 'network-only'
  }
  return path.startsWith('assets/') ? 'cache-first' : 'network-first'
}
