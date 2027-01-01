import { describe, expect, it } from 'vitest'

import { shellAssets, strategyFor } from '../../../src/capture/worker/shell'

const ORIGIN = 'https://192.0.2.10'

describe('shellAssets', () => {
  it('lists each hashed file that the page loads once', () => {
    const html = `<script type="module" crossorigin src="/assets/index-a1.js"></script>
      <link rel="stylesheet" crossorigin href="/assets/index-b2.css">
      <link rel="modulepreload" href="/assets/index-a1.js">
      <link rel="manifest" href="/manifest.webmanifest">`
    expect(shellAssets(html)).toEqual(['/assets/index-a1.js', '/assets/index-b2.css'])
  })
})

describe('strategyFor', () => {
  it.each([
    ['GET', `${ORIGIN}/assets/index-a1.js`, 'cache-first'],
    ['GET', `${ORIGIN}/`, 'network-first'],
    ['GET', `${ORIGIN}/manifest.webmanifest`, 'network-first'],
    ['GET', `${ORIGIN}/api/owned?since=0`, 'network-only'],
    ['POST', `${ORIGIN}/api/captures`, 'network-only'],
    ['GET', `${ORIGIN}/health`, 'network-only'],
    ['GET', 'https://covers.example/assets/a.jpg', 'network-only'],
  ])('%s %s is %s', (method, url, expected) => {
    expect(strategyFor(method, new URL(url), ORIGIN)).toBe(expected)
  })
})
