import { mount } from '@vue/test-utils'
import { afterEach, describe, expect, it } from 'vitest'

import { UNSORTED } from '../../../../src/lib/library/shelf'
import AxisTree from '../../../../src/manager/components/library/AxisTree.vue'
import { SUBJECT_TREE } from '../../../support/data'

import type { LibraryTree } from '../../../../src/api/generated/types.gen'

afterEach(() => {
  document.body.innerHTML = ''
})

function tree(node: null | string = null, data: LibraryTree = SUBJECT_TREE) {
  return mount(AxisTree, {
    attachTo: document.body,
    props: { axis: 'subject', node, tree: data },
  })
}

function focusedNode(): string | undefined {
  const active = document.activeElement
  return active instanceof HTMLElement ? active.dataset.node : undefined
}

function labels(wrapper: ReturnType<typeof tree>): string[] {
  return wrapper.findAll('[role="treeitem"] .label').map(item => item.text())
}

describe('AxisTree', () => {
  it('lists the top nodes with their counts and the unsorted node', () => {
    const wrapper = tree()
    expect({
      labels: labels(wrapper),
      counts: wrapper.findAll('[role="treeitem"] .count').map(count => count.text()),
      expanded: wrapper.get('[data-node="philosophy"]').attributes('aria-expanded'),
    }).toEqual({
      labels: ['Philosophy', 'History', 'Unsorted'],
      counts: ['2', '1', '1'],
      expanded: 'false',
    })
  })

  it('opens the ancestors of the selected node', () => {
    const wrapper = tree('philosophy/history-culture')
    expect({
      labels: labels(wrapper),
      selected: wrapper.get('[aria-selected="true"]').attributes('data-node'),
      focusable: wrapper.get('[tabindex="0"]').attributes('data-node'),
    }).toEqual({
      labels: ['Philosophy', 'Philosophy of History & Culture', 'History', 'Unsorted'],
      selected: 'philosophy/history-culture',
      focusable: 'philosophy/history-culture',
    })
  })

  it('moves with the arrow keys, opens a node, and selects with Enter', async () => {
    const wrapper = tree()
    const key = async (node: string, name: string) =>
      wrapper.get(`[data-node="${node}"]`).trigger('keydown', { key: name })
    await key('philosophy', 'ArrowRight')
    await key('philosophy', 'ArrowRight')
    const focusedChild = focusedNode()
    await key('philosophy/history-culture', 'ArrowDown')
    await key('history', 'End')
    await key(UNSORTED, 'Enter')
    await key(UNSORTED, 'x')
    expect({
      focusedChild,
      focused: focusedNode(),
      selected: wrapper.emitted('select'),
    }).toEqual({
      focusedChild: 'philosophy/history-culture',
      focused: UNSORTED,
      selected: [[UNSORTED]],
    })
  })

  it('opens and closes a node with Space and selects a leaf with Space', async () => {
    const wrapper = tree()
    const space = async (node: string) =>
      wrapper.get(`[data-node="${node}"]`).trigger('keydown', { key: ' ' })
    await space('philosophy')
    const opened = labels(wrapper)
    await space('philosophy')
    const closed = labels(wrapper)
    await space(UNSORTED)
    expect({ opened, closed, selected: wrapper.emitted('select') }).toEqual({
      opened: ['Philosophy', 'Philosophy of History & Culture', 'History', 'Unsorted'],
      closed: ['Philosophy', 'History', 'Unsorted'],
      selected: [[UNSORTED]],
    })
  })

  it('opens and closes a node by its disclosure mark and selects by click', async () => {
    const wrapper = tree()
    await wrapper.get('[data-node="philosophy"] .twisty').trigger('click')
    const opened = labels(wrapper).length
    await wrapper.get('[data-node="philosophy"] .twisty').trigger('click')
    await wrapper.get('[data-node="history"]').trigger('click')
    await wrapper.get('.every').trigger('click')
    expect({
      opened,
      closed: labels(wrapper).length,
      selected: wrapper.emitted('select'),
    }).toEqual({ opened: 4, closed: 3, selected: [['history'], [null]] })
  })

  it('switches the axis and reports an axis without nodes', async () => {
    const wrapper = tree(null, { nodes: [], unsorted: null })
    await wrapper.get('#library-axis').setValue('author')
    await wrapper.get('#library-axis').setValue('unknown')
    expect([
      wrapper.emitted('update:axis'),
      wrapper.text().includes('No nodes.'),
    ]).toEqual([[['author']], true])
  })
})
