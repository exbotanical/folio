import type { LibraryNode } from '../../api/generated/types.gen'

/** A node of an axis's tree, in the order that the tree shows it. */
export interface TreeItem {
  id: string
  label: string
  count: number
  parent: null | string
  /** The depth from 1 for a top-level node. */
  level: number
  hasChildren: boolean
}

/** The nodes with each parent before its children, siblings in their given order. */
export function treeItems(nodes: readonly LibraryNode[]): TreeItem[] {
  const ids = new Set(nodes.map(node => node.id))
  const children = new Map<null | string, LibraryNode[]>()
  for (const node of nodes) {
    const parent = node.parent != null && ids.has(node.parent) ? node.parent : null
    children.set(parent, [...(children.get(parent) ?? []), node])
  }
  const items: TreeItem[] = []
  const visit = (parent: null | string, level: number): void => {
    for (const node of children.get(parent) ?? []) {
      items.push({
        id: node.id,
        label: node.label,
        count: node.count,
        parent,
        level,
        hasChildren: children.has(node.id),
      })
      visit(node.id, level + 1)
    }
  }
  visit(null, 1)
  return items
}

/** The items whose ancestors are all expanded. */
export function visibleItems(
  items: readonly TreeItem[],
  expanded: ReadonlySet<string>,
): TreeItem[] {
  const shown = new Set<string>()
  return items.filter(item => {
    const visible =
      item.parent === null || (shown.has(item.parent) && expanded.has(item.parent))
    if (visible) {
      shown.add(item.id)
    }
    return visible
  })
}

/** The ids of the item's ancestors, nearest first. */
export function ancestorsOf(items: readonly TreeItem[], id: string): string[] {
  const byId = new Map(items.map(item => [item.id, item]))
  const ancestors: string[] = []
  let parent = byId.get(id)?.parent ?? null
  while (parent !== null && !ancestors.includes(parent)) {
    ancestors.push(parent)
    parent = byId.get(parent)?.parent ?? null
  }
  return ancestors
}

/** The focus and the expanded items after a key press in the tree. */
export interface TreeMove {
  focus: string
  expanded: Set<string>
}

/**
 * The result of a navigation key of the tree view pattern: Up and Down move between the visible
 * items, Home and End to the first and last; Right expands a closed item or moves into an open
 * one, and Left closes an open item or moves to its parent. `null` for any other key.
 */
export function navigate(
  items: readonly TreeItem[],
  expanded: ReadonlySet<string>,
  focused: string,
  key: string,
): null | TreeMove {
  const visible = visibleItems(items, expanded)
  const index = visible.findIndex(item => item.id === focused)
  const current = visible[index]
  if (!current) {
    return null
  }
  const open = new Set(expanded)
  const at = (position: number): TreeMove => ({
    focus: visible[Math.min(Math.max(position, 0), visible.length - 1)]?.id ?? focused,
    expanded: open,
  })
  switch (key) {
    case 'ArrowDown': {
      return at(index + 1)
    }
    case 'ArrowUp': {
      return at(index - 1)
    }
    case 'Home': {
      return at(0)
    }
    case 'End': {
      return at(visible.length - 1)
    }
    case 'ArrowRight': {
      if (!current.hasChildren) {
        return at(index)
      }
      if (open.has(current.id)) {
        return at(index + 1)
      }
      open.add(current.id)
      return { focus: current.id, expanded: open }
    }
    case 'ArrowLeft': {
      if (current.hasChildren && open.has(current.id)) {
        open.delete(current.id)
        return { focus: current.id, expanded: open }
      }
      return { focus: current.parent ?? current.id, expanded: open }
    }
    default: {
      return null
    }
  }
}
