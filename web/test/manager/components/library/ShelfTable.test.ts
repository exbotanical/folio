import { mount } from '@vue/test-utils'
import { afterEach, describe, expect, it } from 'vitest'
import { createMemoryHistory, createRouter } from 'vue-router'

import { NOTHING } from '../../../../src/lib/library/selection'
import ShelfTable from '../../../../src/manager/components/library/ShelfTable.vue'
import { libraryRow, ROWS } from '../../../support/data'

import type { Order, Sort } from '../../../../src/api/generated/types.gen'
import type { Selection } from '../../../../src/lib/library/selection'

const SORT: Sort = 'title'
const ORDER: Order = 'asc'

// The selection that the table last chose.
let current: Selection = NOTHING

afterEach(() => {
  document.body.innerHTML = ''
  current = NOTHING
})

function table(selection: Selection = NOTHING, rows = ROWS) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/:path(.*)*', component: { template: '<div />' } }],
  })
  const wrapper = mount(ShelfTable, {
    attachTo: document.body,
    global: { plugins: [router] },
    props: {
      rows,
      sort: SORT,
      order: ORDER,
      selection,
      formLabels: new Map([['treatise', 'Treatise']]),
      onSelect: async (chosen: Selection) => {
        current = chosen
        await wrapper.setProps({ selection: chosen })
      },
    },
  })
  return wrapper
}

function boxes(wrapper: ReturnType<typeof table>) {
  return wrapper.findAll('tbody input[type="checkbox"]')
}

function selected(): readonly number[] {
  return current.ids
}

describe('ShelfTable', () => {
  it('shows each row with its link, form label, badges, and cover', () => {
    const wrapper = table()
    const [first] = wrapper.findAll('[data-test="row"]')
    expect({
      link: first?.get('a').attributes('href'),
      cells: first?.findAll('td').map(cell => cell.text()),
      sorted: wrapper.get('th[aria-sort]').text(),
      placeholders: wrapper.findAll('[data-test="cover-placeholder"]').length,
    }).toEqual({
      link: '/works/1',
      cells: [
        '',
        '',
        'Untergang des Abendlandes',
        'Oswald Spengler',
        '1926',
        'Treatise',
        'EPUBPhysicalOn loan',
      ],
      sorted: 'Title ▲',
      placeholders: 1,
    })
  })

  it('marks an audiobook with its badge', () => {
    const wrapper = table(NOTHING, [
      libraryRow({ id: 9, title: 'Odyssey', badges: ['audiobook'] }),
    ])
    expect(wrapper.get('[data-test="row"]').findAll('td').at(-1)?.text()).toBe(
      'Audiobook',
    )
  })

  it('selects a range with a shift-click and toggles with a click', async () => {
    const wrapper = table()
    await boxes(wrapper)[0]?.trigger('click')
    await boxes(wrapper)[2]?.trigger('click', { shiftKey: true })
    const range = selected()
    await boxes(wrapper)[1]?.trigger('click')
    expect([range, selected()]).toEqual([
      [1, 2, 3],
      [1, 3],
    ])
  })

  it('moves between rows with the arrow keys and extends the selection with Shift', async () => {
    const wrapper = table()
    await boxes(wrapper)[0]?.trigger('click')
    await boxes(wrapper)[0]?.trigger('keydown', { key: 'ArrowDown', shiftKey: true })
    await boxes(wrapper)[1]?.trigger('keydown', { key: 'ArrowDown' })
    const focused = document.activeElement?.getAttribute('aria-label')
    await boxes(wrapper)[2]?.trigger('keydown', { key: ' ', shiftKey: true })
    await boxes(wrapper)[2]?.trigger('keydown', { key: 'ArrowDown' })
    expect([focused, selected()]).toEqual(['Select Iliad', [1, 2, 3]])
  })

  it('selects every row and none from the header box', async () => {
    const wrapper = table()
    const header = wrapper.get('thead input[type="checkbox"]')
    await header.setValue(true)
    const every = selected()
    await header.setValue(false)
    expect([every, selected()]).toEqual([[1, 2, 3], []])
  })

  it('asks to sort by a column', async () => {
    const wrapper = table()
    await wrapper.findAll('th button')[1]?.trigger('click')
    expect(wrapper.emitted('sort')).toEqual([['author']])
  })
})
