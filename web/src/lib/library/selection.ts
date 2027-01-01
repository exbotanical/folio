/** The selected rows, in the order they were selected, and the row that ranges start from. */
export interface Selection {
  ids: readonly number[]
  anchor: null | number
}

export const NOTHING: Selection = { ids: [], anchor: null }

/** Selects the row or removes it from the selection; it becomes the anchor. */
export function toggle(selection: Selection, id: number): Selection {
  const ids = selection.ids.includes(id)
    ? selection.ids.filter(selected => selected !== id)
    : [...selection.ids, id]
  return { ids, anchor: id }
}

/**
 * Adds the rows from the anchor to `id` in the order of `rows`, as a shift-click does; without
 * an anchor among the rows, toggles `id`.
 */
export function extend(
  selection: Selection,
  rows: readonly number[],
  id: number,
): Selection {
  const from = selection.anchor === null ? -1 : rows.indexOf(selection.anchor)
  const to = rows.indexOf(id)
  if (from === -1 || to === -1) {
    return toggle(selection, id)
  }
  const range = rows.slice(Math.min(from, to), Math.max(from, to) + 1)
  const ids = [...selection.ids, ...range.filter(row => !selection.ids.includes(row))]
  return { ids, anchor: selection.anchor }
}

/** Selects every row, or none. */
export function every(rows: readonly number[], selected: boolean): Selection {
  return selected ? { ids: [...rows], anchor: null } : NOTHING
}
