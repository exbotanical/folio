import { afterEach, describe, expect, it } from 'vitest'

import { FakeApi, json } from '../support/api'
import { mountManager, settle } from '../support/manager'

afterEach(() => {
  document.body.innerHTML = ''
})

describe('ManagerApp', () => {
  it('links to each view and opens the library at the root', async () => {
    new FakeApi()
      .on('GET', '/api/library/works', () => json({ total: 0, entries: [] }))
      .install()
    const { wrapper, router } = await mountManager('/')
    expect({
      links: wrapper.findAll('nav a').map(link => link.text()),
      path: router.currentRoute.value.path,
      current: wrapper.get('nav a[aria-current="page"]').text(),
    }).toEqual({
      links: ['Library', 'Intake', 'Add physical item', 'Settings'],
      path: '/library',
      current: 'Library',
    })
  })

  it('moves the focus to the heading of the view it navigates to and titles the page', async () => {
    new FakeApi().on('GET', '/api/settings/fields', () => json([])).install()
    const { router } = await mountManager('/physical')
    await router.push('/settings')
    await settle()
    expect([document.activeElement?.textContent, document.title]).toEqual([
      'Settings',
      'Settings · folio',
    ])
  })

  it("leaves the focus where it is when only the view's query changes", async () => {
    new FakeApi()
      .on('GET', '/api/library/works', () => json({ total: 0, entries: [] }))
      .install()
    const { wrapper, router } = await mountManager('/library')
    wrapper.get<HTMLInputElement>('#library-search').element.focus()
    await router.push('/library?axis=author')
    await settle()
    expect(document.activeElement?.id).toBe('library-search')
  })
})
