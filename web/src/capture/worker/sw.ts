import { SHELL_CACHE, shellAssets, STATIC_FILES, strategyFor } from './shell'

declare const self: ServiceWorkerGlobalScope

// The app's base, the folder of the worker's script; relative URLs in the worker resolve
// against the script as well.
const BASE = new URL('./', self.location.href)
const PAGE = './'

async function install(): Promise<void> {
  const cache = await caches.open(SHELL_CACHE)
  const index = await fetch(PAGE, { cache: 'no-cache' })
  const assets = shellAssets(await index.clone().text())
  await cache.addAll([...STATIC_FILES.filter(path => path !== PAGE), ...assets])
  await cache.put(PAGE, index)
}

async function activate(): Promise<void> {
  const names = await caches.keys()
  await Promise.all(
    names.filter(name => name !== SHELL_CACHE).map(async name => caches.delete(name)),
  )
  await self.clients.claim()
}

async function cacheFirst(request: Request): Promise<Response> {
  const cached = await caches.match(request)
  if (cached) {
    return cached
  }
  const response = await fetch(request)
  if (response.ok) {
    const cache = await caches.open(SHELL_CACHE)
    await cache.put(request, response.clone())
  }
  return response
}

async function networkFirst(request: Request): Promise<Response> {
  // A navigation to any path of the app answers with its one page.
  const key = request.mode === 'navigate' ? PAGE : request
  try {
    const response = await fetch(request)
    if (response.ok) {
      const cache = await caches.open(SHELL_CACHE)
      await cache.put(key, response.clone())
    }
    return response
  } catch (error) {
    const cached = await caches.match(key)
    if (cached) {
      return cached
    }
    throw error
  }
}

self.addEventListener('install', event => {
  event.waitUntil(install().then(async () => self.skipWaiting()))
})

self.addEventListener('activate', event => {
  event.waitUntil(activate())
})

self.addEventListener('fetch', event => {
  const { request } = event
  const strategy = strategyFor(request.method, new URL(request.url), BASE)
  if (strategy === 'cache-first') {
    event.respondWith(cacheFirst(request))
  } else if (strategy === 'network-first') {
    event.respondWith(networkFirst(request))
  }
})
