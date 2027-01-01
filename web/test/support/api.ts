import { configureClient } from '../../src/api/client'
import { client } from '../../src/api/generated/client.gen'

/** The origin that the tests' requests go to. */
export const ORIGIN = 'http://folio.test'

/** A request that the fake API received. */
export interface Received {
  method: string
  path: string
  body: unknown
}

type Handler = (
  params: Readonly<Record<string, string>>,
  body: unknown,
  request: Request,
) => Promise<Response> | Response

interface Route {
  method: string
  pattern: RegExp
  keys: string[]
  handler: Handler
}

/** A JSON response. */
export function json(value: unknown, status = 200): Response {
  return new Response(JSON.stringify(value), {
    status,
    headers: { 'content-type': 'application/json' },
  })
}

/** The error body of the API with a status. */
export function failure(status: number, error = 'refused'): Response {
  return json({ error }, status)
}

/**
 * The server's API, answered in memory through the generated client's `fetch`. A request that
 * no route matches answers 404.
 */
export class FakeApi {
  readonly received: Received[] = []
  private readonly routes: Route[] = []

  /** Answers `method` requests to `path`, whose `:name` segments become the handler's params. */
  on(method: string, path: string, handler: Handler): this {
    const keys: string[] = []
    const source = path.replaceAll(/:(\w+)/g, (_, key: string) => {
      keys.push(key)
      return '([^/]+)'
    })
    this.routes.unshift({ method, pattern: new RegExp(`^${source}$`), keys, handler })
    return this
  }

  /** Sends the generated client's requests to this fake. */
  install(): this {
    configureClient()
    client.setConfig({ baseUrl: ORIGIN, fetch: async request => this.answer(request) })
    return this
  }

  /** The bodies of the received requests to `method` and `path`. */
  bodies(method: string, path: string): unknown[] {
    return this.received
      .filter(request => request.method === method && request.path === path)
      .map(request => request.body)
  }

  private async answer(input: Request | string | URL): Promise<Response> {
    const request = input instanceof Request ? input : new Request(input)
    const url = new URL(request.url)
    const body = await bodyOf(request.clone())
    this.received.push({ method: request.method, path: url.pathname, body })
    for (const route of this.routes) {
      const match =
        route.method === request.method ? route.pattern.exec(url.pathname) : null
      if (match) {
        const params = Object.fromEntries(
          route.keys.map((key, index) => [key, match[index + 1] ?? '']),
        )
        return route.handler(params, body, request)
      }
    }
    return failure(404, 'not found')
  }
}

async function bodyOf(request: Request): Promise<unknown> {
  const type = request.headers.get('content-type') ?? ''
  if (type.startsWith('multipart/form-data')) {
    return request.formData()
  }
  const text = await request.text()
  if (text === '') {
    return null
  }
  const parsed: unknown = JSON.parse(text)
  return parsed
}
