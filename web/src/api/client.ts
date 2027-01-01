import { client } from './generated/client.gen'

/** The status of a request that received no response, such as one sent while offline. */
export const NO_RESPONSE = 0

/** A failed API request: the response status, or `NO_RESPONSE`, and the server's `error`. */
export class ApiError extends Error {
  readonly status: number

  constructor(status: number, message: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
  }

  /** Whether sending the same request later can succeed. */
  get retryable(): boolean {
    return (
      this.status === NO_RESPONSE ||
      this.status === 408 ||
      this.status === 429 ||
      this.status >= 500
    )
  }
}

/** Returns the `error` of an API error body, or `fallback` for any other body. */
export function errorText(body: unknown, fallback: string): string {
  return typeof body === 'object' &&
    body !== null &&
    'error' in body &&
    typeof body.error === 'string'
    ? body.error
    : fallback
}

/** Returns the message of a thrown value for display. */
export function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

/** The path of the page's base element, under which the API's paths resolve. */
export function basePath(): string {
  return new URL('.', document.baseURI).pathname
}

/**
 * Sends the generated client's requests below the page's base, and raises an `ApiError` for
 * every failed one.
 */
export function configureClient(): void {
  client.setConfig({ baseUrl: basePath() })
  client.interceptors.error.use((error, response) => {
    if (error instanceof ApiError) {
      return error
    }
    const fallback = response?.statusText ?? messageOf(error)
    return new ApiError(response?.status ?? NO_RESPONSE, errorText(error, fallback))
  })
}
