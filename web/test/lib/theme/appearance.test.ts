import { describe, expect, it } from 'vitest'

import {
  apiAppearance,
  linkStylesheet,
  resolveScheme,
  THEME_CSS,
} from '../../../src/lib/theme/appearance'
import { FakeApi, json } from '../../support/api'

import type { ColorScheme, Mode } from '../../../src/lib/theme/appearance'

describe('resolveScheme', () => {
  it.each<[Mode, boolean, ColorScheme]>([
    ['system', true, 'dark'],
    ['system', false, 'light'],
    ['light', true, 'light'],
    ['dark', false, 'dark'],
  ])('%s with a dark preference %s gives %s', (mode, dark, scheme) => {
    expect(resolveScheme(mode, dark)).toBe(scheme)
  })
})

describe('linkStylesheet', () => {
  it('links the stylesheet once per version', () => {
    const head = document.createElement('head')
    linkStylesheet(head, '"a"')
    linkStylesheet(head, '"a"')
    const first = head.querySelector('link')
    linkStylesheet(head, '"b"')
    expect({
      links: head.querySelectorAll('link').length,
      same: head.querySelector('link') === first,
      href: head.querySelector('link')?.getAttribute('href'),
      rel: head.querySelector('link')?.rel,
    }).toEqual({
      links: 1,
      same: true,
      href: `${THEME_CSS}?v=${encodeURIComponent('"b"')}`,
      rel: 'stylesheet',
    })
  })
})

describe('apiAppearance', () => {
  it('reads, saves, and versions the appearance through the API', async () => {
    const view = { theme: 'night', mode: 'dark', themes: [] }
    const api = new FakeApi()
      .on('GET', '/api/appearance', () => json(view))
      .on('PUT', '/api/appearance', () => json(view))
      .on(
        'GET',
        '/api/appearance/theme.css',
        () =>
          new Response(':root {}', {
            headers: { 'etag': '"v1"', 'content-type': 'text/css' },
          }),
      )
      .install()
    const service = apiAppearance()
    const results = [await service.read(), await service.save({ mode: 'dark' })]
    expect({
      results,
      version: await service.version(),
      saved: api.bodies('PUT', '/api/appearance'),
    }).toEqual({ results: [view, view], version: '"v1"', saved: [{ mode: 'dark' }] })
  })
})
