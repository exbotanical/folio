import { Buffer } from 'node:buffer'

import { test as base } from '@playwright/test'

import { fieldsOf } from '../src/lib/fields/owners'
import { entry, FIELDS, FORMS, GENRES } from '../test/support/data'

import { LibraryApi } from './library'

import type {
  AppearanceView,
  ApplyOutcome,
  CaptureAck,
  Draft,
  FieldEntry,
  IntakeEntryView,
  IsbnSummary,
  OwnedPage,
} from '../src/api/generated/types.gen'
import type { Page, Request, Route } from '@playwright/test'

/** A request that a fake received, with its JSON body. */
export interface Sent {
  method: string
  path: string
  body: unknown
}

function bodyOf(request: Request): unknown {
  const body: unknown = request.postDataJSON()
  return body
}

/** The manager's API, answered in the page through `page.route`. */
export class ManagerApi {
  entries: IntakeEntryView[] = [
    entry({ id: 1, status: 'pending', proposal: null, path: '/inbox/decline.epub' }),
    entry({
      id: 2,
      status: 'review',
      path: '/inbox/signed.pdf',
      proposal: {
        ...entry().proposal,
        draft: entry().proposal?.draft ?? draftOf(),
        write_block: 'signed',
      },
    }),
  ]
  readonly sent: Sent[] = []
  readonly library = new LibraryApi()
  /** The path prefix that a reverse proxy serves the app under, which the API's paths carry. */
  prefix = ''
  appearance: AppearanceView = {
    theme: 'default',
    mode: 'system',
    themes: [
      {
        id: 'default',
        name: 'Default',
        appearances: ['light', 'dark'],
        valid: true,
        error: null,
        warnings: [],
      },
    ],
  }

  async install(page: Page): Promise<void> {
    await page.route('**/api/**', async route => this.answer(route))
  }

  private async answer(route: Route): Promise<void> {
    const request = route.request()
    const url = new URL(request.url())
    const method = request.method()
    const body = method === 'GET' ? null : bodyOf(request)
    this.sent.push({ method, path: url.pathname, body })
    if (this.prefix !== '' && url.pathname.startsWith(`${this.prefix}/`)) {
      url.pathname = url.pathname.slice(this.prefix.length)
    }
    const { pathname } = url
    if (await this.library.answer(route, method, url, body)) {
      return
    }
    const id = Number(/^\/api\/intake\/(\d+)/.exec(pathname)?.[1])
    const key = `${method} ${pathname.replace(/\/\d+(?=\/|$)/, '/:id')}`
    switch (key) {
      case 'GET /api/intake': {
        await route.fulfill({ json: this.entries })
        return
      }
      case 'GET /api/intake/:id': {
        await this.fulfillEntry(route, id)
        return
      }
      case 'POST /api/intake/scan': {
        await route.fulfill({ json: { entries: [] } })
        return
      }
      case 'POST /api/intake/:id/identify': {
        this.change(id, { status: 'review', proposal: entry().proposal })
        await this.fulfillEntry(route, id)
        return
      }
      case 'PUT /api/intake/:id/draft': {
        const current = this.find(id)
        if (current?.proposal && isDraft(body)) {
          this.change(id, { proposal: { ...current.proposal, draft: body } })
        }
        await this.fulfillEntry(route, id)
        return
      }
      case 'POST /api/intake/:id/apply': {
        this.change(id, { status: 'applied' })
        const applied: ApplyOutcome = {
          outcome: 'applied',
          entry: id,
          work: 1,
          edition: 1,
          item: 'b7q2',
          file: 'Spengler, Oswald - The Decline of the West (1991) [b7q2].epub',
          source_removed: true,
        }
        await route.fulfill({ json: applied })
        return
      }
      case 'POST /api/intake/:id/reject': {
        this.change(id, { status: 'rejected' })
        await this.fulfillEntry(route, id)
        return
      }
      case 'POST /api/intake/physical': {
        const created = entry({
          id: 3,
          source: 'capture',
          path: null,
          capture: {
            uuid: '5f0c2b8e-7d1a-4c3e-9b2f-0a1b2c3d4e5f',
            isbn: '9780195066340',
          },
          proposal: { ...entry().proposal, draft: draftOf('physical') },
        })
        this.entries = [...this.entries, created]
        await route.fulfill({ status: 201, json: created })
        return
      }
      case 'GET /api/settings/fields': {
        await route.fulfill({ json: FIELDS })
        return
      }
      case 'GET /api/settings/genres': {
        await route.fulfill({ json: GENRES })
        return
      }
      case 'GET /api/settings/forms': {
        await route.fulfill({ json: FORMS })
        return
      }
      case 'GET /api/appearance': {
        await route.fulfill({ json: this.appearance })
        return
      }
      case 'PUT /api/appearance': {
        this.appearance = { ...this.appearance, ...selectionOf(body) }
        await route.fulfill({ json: this.appearance })
        return
      }
      case 'GET /api/appearance/theme.css': {
        await route.fulfill({
          body: ':root {}',
          headers: { 'content-type': 'text/css', 'etag': '"default"' },
        })
        return
      }
      default: {
        await route.fulfill({ status: 404, json: { error: 'not found' } })
      }
    }
  }

  find(id: number): IntakeEntryView | undefined {
    return this.entries.find(stored => stored.id === id)
  }

  private change(id: number, fields: Partial<IntakeEntryView>): void {
    this.entries = this.entries.map(stored =>
      stored.id === id ? { ...stored, ...fields } : stored,
    )
  }

  private async fulfillEntry(route: Route, id: number): Promise<void> {
    const stored = this.find(id)
    await (stored
      ? route.fulfill({ json: stored })
      : route.fulfill({
          status: 404,
          json: { error: 'the intake entry does not exist' },
        }))
  }
}

/** A JPEG image of one pixel. */
const JPEG = Buffer.from(
  '/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/wAALCAABAAEBAREA/8QAFAABAAAAAAAAAAAAAAAAAAAACf/EABQQAQAAAAAAAAAAAAAAAAAAAAD/2gAIAQEAAD8AKp//2Q==',
  'base64',
)

function draftOf(kind: 'file' | 'physical' = 'file'): Draft {
  const base = entry().proposal?.draft
  if (!base) {
    throw new Error('the fixture entry has no draft')
  }
  return { ...base, item: { ...base.item, kind } }
}

/** The theme and mode that a request body names. */
function selectionOf(body: unknown): Partial<Pick<AppearanceView, 'mode' | 'theme'>> {
  if (typeof body !== 'object' || body === null) {
    return {}
  }
  const mode = 'mode' in body ? body.mode : undefined
  return {
    ...('theme' in body && typeof body.theme === 'string' ? { theme: body.theme } : {}),
    ...(mode === 'system' || mode === 'light' || mode === 'dark' ? { mode } : {}),
  }
}

function isDraft(value: unknown): value is Draft {
  return (
    typeof value === 'object' &&
    value !== null &&
    'work' in value &&
    'edition' in value &&
    'item' in value
  )
}

/** The capture listener's endpoints, answered in the page; while `offline`, every request fails. */
export class CaptureApi {
  offline = false
  readonly uploads: string[] = []
  /** The capture part and the count of photo parts of each upload. */
  readonly bodies: unknown[] = []
  readonly photos: number[] = []
  readonly recorded = new Set<string>()
  owned: OwnedPage = {
    entries: [{ edition: 1, title: 'The Decline of the West', isbns: ['9780195066340'] }],
    cursor: 1,
  }
  fields: FieldEntry[] = fieldsOf(FIELDS, 'physical')
  /** The records of the ISBN lookup, whose covers are JPEG images under their keys. */
  readonly summaries = new Map<string, IsbnSummary>([
    [
      '9780195066340',
      {
        isbn: '9780195066340',
        title: 'The Decline of the West',
        subtitle: null,
        creators: ['Oswald Spengler'],
        publisher: 'Oxford University Press',
        year: 1991,
        cover: 'c'.repeat(64),
      },
    ],
  ])

  async install(page: Page): Promise<void> {
    await page.route('**/api/**', async route => this.answer(route))
  }

  private async answer(route: Route): Promise<void> {
    if (this.offline) {
      await route.abort('internetdisconnected')
      return
    }
    const request = route.request()
    const url = new URL(request.url())
    const isbn = /^\/api\/isbn\/([^/]+)$/.exec(url.pathname)?.[1]
    const summary = isbn === undefined ? undefined : this.summaries.get(isbn)
    if (isbn !== undefined) {
      await (summary
        ? route.fulfill({ json: summary })
        : route.fulfill({ status: 404, json: { error: 'not found' } }))
    } else if (/^\/api\/covers\/c{64}$/.test(url.pathname)) {
      await route.fulfill({ contentType: 'image/jpeg', body: JPEG })
    } else if (url.pathname === '/api/copy-fields') {
      await route.fulfill({ json: this.fields })
    } else if (url.pathname === '/api/owned') {
      const since = Number(url.searchParams.get('since') ?? 0)
      await route.fulfill({
        json: since >= this.owned.cursor ? { entries: [], cursor: since } : this.owned,
      })
    } else if (url.pathname === '/api/captures' && request.method() === 'POST') {
      const posted = request.postData() ?? ''
      const uuid = /"uuid":"([^"]+)"/.exec(posted)?.[1] ?? ''
      const part = /^\{"uuid".*\}$/m.exec(posted)?.[0]
      const body: unknown = part === undefined ? null : JSON.parse(part)
      this.bodies.push(body)
      this.photos.push(posted.split('name="photo"').length - 1)
      this.uploads.push(uuid)
      this.recorded.add(uuid)
      const ack: CaptureAck = { uuid, entry: this.recorded.size }
      await route.fulfill({ json: ack })
    } else {
      await route.fulfill({ status: 404, json: { error: 'not found' } })
    }
  }
}

export const test = base.extend<{ manager: ManagerApi; capture: CaptureApi }>({
  manager: async ({ page }, use) => {
    const api = new ManagerApi()
    await api.install(page)
    await use(api)
  },
  capture: async ({ page }, use) => {
    const api = new CaptureApi()
    await api.install(page)
    await use(api)
  },
})

export { expect } from '@playwright/test'
