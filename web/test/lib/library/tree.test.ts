import { describe, expect, it } from 'vitest'

import {
  ancestorsOf,
  navigate,
  treeItems,
  visibleItems,
} from '../../../src/lib/library/tree'

import type { LibraryNode } from '../../../src/api/generated/types.gen'

const NODES: LibraryNode[] = [
  { id: 'b', label: 'B', parent: 'a', count: 1 },
  { id: 'a', label: 'A', parent: null, count: 3 },
  { id: 'c', label: 'C', parent: 'b', count: 1 },
  { id: 'd', label: 'D', parent: null, count: 0 },
  { id: 'e', label: 'E', parent: 'missing', count: 2 },
]

const ITEMS = treeItems(NODES)

describe('treeItems', () => {
  it('puts each parent before its children and a node with a missing parent at the top', () => {
    expect(ITEMS.map(item => [item.id, item.level, item.hasChildren])).toEqual([
      ['a', 1, true],
      ['b', 2, true],
      ['c', 3, false],
      ['d', 1, false],
      ['e', 1, false],
    ])
  })
})

describe('visibleItems', () => {
  it.each<[string[], string[]]>([
    [[], ['a', 'd', 'e']],
    [['a'], ['a', 'b', 'd', 'e']],
    [['b'], ['a', 'd', 'e']],
    [
      ['a', 'b'],
      ['a', 'b', 'c', 'd', 'e'],
    ],
  ])('shows the children of the expanded nodes %j', (expanded, shown) => {
    expect(visibleItems(ITEMS, new Set(expanded)).map(item => item.id)).toEqual(shown)
  })
})

describe('ancestorsOf', () => {
  it('lists the ancestors nearest first', () => {
    expect([ancestorsOf(ITEMS, 'c'), ancestorsOf(ITEMS, 'a')]).toEqual([['b', 'a'], []])
  })
})

describe('navigate', () => {
  it.each<[string, string[], string, string, string[]]>([
    ['ArrowDown', [], 'a', 'd', []],
    ['ArrowDown', ['a'], 'a', 'b', ['a']],
    ['ArrowDown', [], 'e', 'e', []],
    ['ArrowUp', [], 'd', 'a', []],
    ['ArrowUp', [], 'a', 'a', []],
    ['Home', [], 'e', 'a', []],
    ['End', [], 'a', 'e', []],
    ['ArrowRight', [], 'a', 'a', ['a']],
    ['ArrowRight', ['a'], 'a', 'b', ['a']],
    ['ArrowRight', [], 'd', 'd', []],
    ['ArrowLeft', ['a'], 'a', 'a', []],
    ['ArrowLeft', ['a'], 'b', 'a', ['a']],
    ['ArrowLeft', [], 'd', 'd', []],
  ])('%s from %j on %s focuses %s', (key, expanded, focused, focus, after) => {
    const move = navigate(ITEMS, new Set(expanded), focused, key)
    expect({ focus: move?.focus, expanded: [...(move?.expanded ?? [])] }).toEqual({
      focus,
      expanded: after,
    })
  })

  it.each([
    ['another key', 'a', 'x'],
    ['a hidden item', 'c', 'ArrowDown'],
  ])('does nothing for %s', (_, focused, key) => {
    expect(navigate(ITEMS, new Set(), focused, key)).toBeNull()
  })
})
