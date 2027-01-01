const NAME = 'folio-capture'
const VERSION = 1

/** The captures that wait for the server's acknowledgement, keyed by UUID. */
export const CAPTURES = 'captures'
/** The owned editions, keyed by edition id. */
export const OWNED = 'owned'
/** Single values, such as the owned list's cursor and the copy fields, keyed by name. */
export const META = 'meta'

/** Opens the app's database, creating its stores on first use. */
export async function openDatabase(factory: IDBFactory): Promise<IDBDatabase> {
  const request = factory.open(NAME, VERSION)
  request.addEventListener('upgradeneeded', () => {
    const database = request.result
    database.createObjectStore(CAPTURES, { keyPath: 'uuid' })
    database.createObjectStore(OWNED, { keyPath: 'edition' })
    database.createObjectStore(META)
  })
  return result(request)
}

/**
 * Opens the app's database, or returns `null` when the browser has no IndexedDB or refuses to
 * open it, as a private window or blocked site storage can.
 */
export async function openStorage(
  factory: IDBFactory | undefined,
): Promise<IDBDatabase | null> {
  return factory ? openDatabase(factory).catch(() => null) : null
}

/** The result of a request once it succeeds. */
export async function result<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.addEventListener('success', () => {
      resolve(request.result)
    })
    request.addEventListener('error', () => {
      reject(request.error ?? new Error('an IndexedDB request failed'))
    })
  })
}

/** Resolves once the transaction commits. */
export async function committed(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.addEventListener('complete', () => {
      resolve()
    })
    transaction.addEventListener('error', () => {
      reject(transaction.error ?? new Error('an IndexedDB transaction failed'))
    })
    transaction.addEventListener('abort', () => {
      reject(transaction.error ?? new Error('an IndexedDB transaction was aborted'))
    })
  })
}

/** Reads the value stored under `key` in the meta store. */
export async function readMeta(database: IDBDatabase, key: string): Promise<unknown> {
  const value: unknown = await result(
    database.transaction(META, 'readonly').objectStore(META).get(key),
  )
  return value
}

/** Stores `value` under `key` in the meta store. */
export async function writeMeta(
  database: IDBDatabase,
  key: string,
  value: unknown,
): Promise<void> {
  const transaction = database.transaction(META, 'readwrite')
  transaction.objectStore(META).put(value, key)
  await committed(transaction)
}
