import { roleLabel, roleLevel } from './roles'

import type {
  ContributorDraft,
  Draft,
  EditionDraft,
  WorkDraft,
} from '../../api/generated/types.gen'
import type { Level } from './roles'

/**
 * Returns why the server would refuse to apply the draft, as it checks it: both titles are
 * present, every contributor has a role of their level, and a chosen form is configured.
 */
export function draftProblems(draft: Draft, formKeys: readonly string[]): string[] {
  return [...workProblems(draft.work, formKeys), ...editionProblems(draft.edition)]
}

/** Returns why the server would refuse the work of a draft. */
export function workProblems(work: WorkDraft, formKeys: readonly string[]): string[] {
  const problems: string[] = []
  if (work.preferred_title.trim() === '') {
    problems.push('The work has no preferred title.')
  }
  problems.push(...contributorProblems(work.contributors ?? [], 'work'))
  const form = work.form
  if (form != null && !formKeys.includes(form)) {
    problems.push(`${form} is not a configured form.`)
  }
  return problems
}

/** Returns why the server would refuse the edition of a draft. */
export function editionProblems(edition: EditionDraft): string[] {
  const problems: string[] = []
  if (edition.title_proper.trim() === '') {
    problems.push('The edition has no title.')
  }
  problems.push(...contributorProblems(edition.contributors ?? [], 'edition'))
  return problems
}

function contributorProblems(
  people: readonly ContributorDraft[],
  level: Level,
): string[] {
  return people.flatMap(person => {
    const name = person.name.trim() === '' ? 'A contributor' : person.name
    if (person.role == null) {
      return [`${name} has no role.`]
    }
    return roleLevel(person.role) === level
      ? []
      : [`${name}: ${roleLabel(person.role)} does not belong to the ${level}.`]
  })
}
