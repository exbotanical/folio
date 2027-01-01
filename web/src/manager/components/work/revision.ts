import {
  assembleEdition,
  assembleItem,
  assembleWork,
  editionForm,
  itemForm,
  workForm,
} from '../review/draft'

import type { FieldEntry, WorkRevision } from '../../../api/generated/types.gen'
import type { EditionForm, ItemForm, WorkForm } from '../review/draft'

/** The editor's state of an item of the work. */
export interface ItemRevisionForm {
  id: string
  heading: string
  form: ItemForm
}

/** The editor's state of an edition of the work, with its items. */
export interface EditionRevisionForm {
  id: number
  heading: string
  form: EditionForm
  items: ItemRevisionForm[]
}

/** The work page editor's state: the forms of the work, its editions, and their items. */
export interface RevisionForm {
  work: WorkForm
  editions: EditionRevisionForm[]
}

export function revisionForm(
  revision: WorkRevision,
  entries: readonly FieldEntry[],
): RevisionForm {
  return {
    work: workForm(revision.work, entries),
    editions: revision.editions.map(edition => ({
      id: edition.id,
      heading: `Edition: ${edition.edition.title_proper}`,
      form: editionForm(edition.edition, entries),
      items: (edition.items ?? []).map(item => ({
        id: item.id,
        heading: `${item.item.kind === 'physical' ? 'Physical copy' : 'File'} ${item.id}`,
        form: itemForm(item.item, entries),
      })),
    })),
  }
}

/**
 * The revision that the form describes, and why the server would refuse it; the problems of an
 * edition or an item begin with its heading.
 */
export function assembleRevision(
  form: RevisionForm,
  entries: readonly FieldEntry[],
  formKeys: readonly string[],
): { revision: WorkRevision; problems: string[] } {
  const work = assembleWork(form.work, entries, formKeys)
  const problems = [...work.problems]
  const editions = form.editions.map(edition => {
    const assembled = assembleEdition(edition.form, entries)
    problems.push(...assembled.problems.map(problem => `${edition.heading}: ${problem}`))
    const items = edition.items.map(item => {
      const collected = assembleItem(item.form, entries)
      problems.push(...collected.problems.map(problem => `${item.heading}: ${problem}`))
      return { id: item.id, item: collected.value }
    })
    return { id: edition.id, edition: assembled.value, items }
  })
  return { revision: { work: work.value, editions }, problems }
}
