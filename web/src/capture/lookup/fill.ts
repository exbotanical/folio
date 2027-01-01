import type { CaptureDetails, IsbnSummary } from '../../api/generated/types.gen'

/** The text of the capture form's bibliographic fields. */
export interface DetailsForm {
  title: string
  subtitle: string
  /** The authors' names, separated by semicolons. */
  creators: string
  publisher: string
  year: string
}

export const EMPTY_DETAILS: Readonly<DetailsForm> = {
  title: '',
  subtitle: '',
  creators: '',
  publisher: '',
  year: '',
}

const NAMES: readonly (keyof DetailsForm)[] = [
  'title',
  'subtitle',
  'creators',
  'publisher',
  'year',
]

/** The text that a lookup's record gives each field. */
export function detailsOf(summary: IsbnSummary): DetailsForm {
  return {
    title: summary.title,
    subtitle: summary.subtitle ?? '',
    creators: summary.creators.join('; '),
    publisher: summary.publisher ?? '',
    year: summary.year == null ? '' : String(summary.year),
  }
}

/**
 * The form with `next` in each field that is empty or still holds what the previous lookup,
 * `filled`, gave it, and the names of the fields that changed; a field the person typed in keeps
 * their text.
 */
export function fillDetails(
  current: DetailsForm,
  filled: DetailsForm,
  next: DetailsForm,
): { form: DetailsForm; changed: (keyof DetailsForm)[] } {
  const form = { ...current }
  const changed: (keyof DetailsForm)[] = []
  for (const name of NAMES) {
    const kept = current[name].trim()
    if ((kept === '' || kept === filled[name]) && next[name] !== current[name]) {
      form[name] = next[name]
      changed.push(name)
    }
  }
  return { form, changed }
}

function text(value: string): null | string {
  const trimmed = value.trim()
  return trimmed === '' ? null : trimmed
}

/** The capture's values of the form, or a problem when the year is not a whole number. */
export function captureDetails(form: DetailsForm): {
  details: CaptureDetails
  problem: null | string
} {
  const year = form.year.trim()
  const valid = year === '' || /^-?\d{1,4}$/.test(year)
  return {
    details: {
      title: text(form.title),
      subtitle: text(form.subtitle),
      creators: form.creators
        .split(';')
        .map(name => name.trim())
        .filter(name => name !== ''),
      publisher: text(form.publisher),
      year: valid && year !== '' ? Number(year) : null,
    },
    problem: valid ? null : 'The year is not a whole number.',
  }
}
