const ISBN13_PREFIXES = new Set(['978', '979'])

/** The lengths of an EAN-13 with a 2-digit or 5-digit add-on, which a scanner can append. */
const ADD_ON_LENGTHS = new Set([15, 18])

/**
 * Returns the ISBN-13 that typed or scanned input names, or `null` when it names none: the
 * input without spaces, hyphens, and a leading `ISBN`, as an ISBN-10 or an ISBN-13 with a valid
 * check digit, or an EAN-13 followed by a price add-on.
 */
export function normalizeIsbn(input: string): null | string {
  const compact = input
    .trim()
    .replace(/^isbn(?:-1[03])?:?/i, '')
    .replaceAll(/[\s-]/g, '')
    .toUpperCase()
  if (/^\d{9}[\dX]$/.test(compact)) {
    return isValidIsbn10(compact) ? isbn10To13(compact) : null
  }
  const digits = ADD_ON_LENGTHS.has(compact.length) ? compact.slice(0, 13) : compact
  return /^\d{13}$/.test(digits) &&
    ISBN13_PREFIXES.has(digits.slice(0, 3)) &&
    isValidIsbn13(digits)
    ? digits
    : null
}

function isValidIsbn10(isbn: string): boolean {
  const sum = [...isbn].reduce(
    (total, char, index) => total + (char === 'X' ? 10 : Number(char)) * (10 - index),
    0,
  )
  return sum % 11 === 0
}

function isValidIsbn13(isbn: string): boolean {
  return checkDigit13(isbn.slice(0, 12)) === Number(isbn.charAt(12))
}

function checkDigit13(first12: string): number {
  const sum = [...first12].reduce(
    (total, char, index) => total + Number(char) * (index % 2 === 0 ? 1 : 3),
    0,
  )
  return (10 - (sum % 10)) % 10
}

function isbn10To13(isbn10: string): string {
  const first12 = `978${isbn10.slice(0, 9)}`
  return `${first12}${checkDigit13(first12)}`
}
