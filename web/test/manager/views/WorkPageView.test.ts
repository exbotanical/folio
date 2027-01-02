import { afterEach, describe, expect, it, vi } from 'vitest'

import { localDate } from '../../../src/lib/library/describe'
import { failure, FakeApi, json } from '../../support/api'
import {
  audiobookPage,
  FIELDS,
  FORMS,
  GENRES,
  revision,
  workPage,
} from '../../support/data'
import { mountManager, settle } from '../../support/manager'

import type { WorkPage } from '../../../src/api/generated/types.gen'

afterEach(() => {
  document.body.innerHTML = ''
})

function fake(page: WorkPage = workPage()): FakeApi {
  return new FakeApi()
    .on('GET', '/api/works/:id/page', () => json(page))
    .on('GET', '/api/settings/fields', () => json(FIELDS))
    .on('GET', '/api/settings/genres', () => json(GENRES))
    .on('GET', '/api/settings/forms', () => json(FORMS))
    .on('PUT', '/api/works/:id', () => json(page))
    .on('POST', '/api/items/:item/open', () => new Response(null, { status: 204 }))
    .on('POST', '/api/items/:item/loans', () => json(page.editions[0]?.items[1], 201))
    .on('POST', '/api/loans/:id/return', () => json({}))
    .on('GET', '/api/works/:id/revision', () => json(revision()))
    .on('PUT', '/api/works/:id/revision', () => json(page))
    .on('DELETE', '/api/works/:id', () => new Response(null, { status: 204 }))
    .on('DELETE', '/api/items/:item', () => new Response(null, { status: 204 }))
    .on('GET', '/api/library/works', () => json({ total: 0, entries: [] }))
    .on('GET', '/api/library/tree/:axis', () => json({ nodes: [] }))
    .on('GET', '/api/locations', () => json([]))
    .install()
}

/** The open confirmation dialog, which the document holds outside the app. */
function dialog(): HTMLElement {
  const found = document.querySelector<HTMLElement>('[data-test="delete-dialog"]')
  if (!found) {
    throw new Error('no open dialog')
  }
  return found
}

function dialogButton(text: string): HTMLElement {
  const found = [...dialog().querySelectorAll<HTMLElement>('button')].find(
    candidate => candidate.textContent.trim() === text,
  )
  if (!found) {
    throw new Error(`no dialog button ${text}`)
  }
  return found
}

function lentPage(): WorkPage {
  const page = workPage()
  const copy = page.editions[0]?.items[1]
  if (copy) {
    copy.loans = [{ id: 4, item: 'k3m9', borrower: 'A. Reader', loaned_at: '2026-12-01' }]
  }
  return page
}

function button(
  wrapper: Awaited<ReturnType<typeof mountManager>>['wrapper'],
  text: string,
) {
  const found = wrapper
    .findAll('button')
    .find(candidate => candidate.text().startsWith(text))
  if (!found) {
    throw new Error(`no button ${text}`)
  }
  return found
}

describe('WorkPageView', () => {
  it('shows the master entry, the edition, and its items', async () => {
    fake()
    const { wrapper } = await mountManager('/works/1')
    const items = wrapper.findAll('[data-test="item"]')
    expect({
      heading: wrapper.get('h1').text(),
      work: /Oswald Spengler.*Philosophy.*Treatise.*Form unverified.*1918-1922.*Read on2026-12-01/.test(
        wrapper.get('.work dl').text(),
      ),
      edition:
        /New York, Knopf, 1926.*TranslatorCharles Francis Atkinson.*26009486.*v\. 1: Form and Actuality/.test(
          wrapper.get('[data-test="edition"] dl').text(),
        ),
      cover: wrapper.get('[data-test="edition"] img').attributes('src'),
      file: items[0]?.text().includes('45% on Kobo'),
      download: items[0]?.get('a').attributes('href'),
      copy: /Study › Shelf A.*fine.*SignedYes.*Foxing/.test(items[1]?.text() ?? ''),
    }).toEqual({
      heading: 'Untergang des Abendlandes',
      work: true,
      edition: true,
      cover: 'api/editions/10/cover',
      file: true,
      download: 'files/b7q2?download=1',
      copy: true,
    })
  })

  it('shows an audiobook with its tracks and duration, opens its folder, and downloads a ZIP archive', async () => {
    const api = fake(audiobookPage())
    const { wrapper } = await mountManager('/works/1')
    const item = wrapper.findAll('[data-test="item"]')[0]
    await button(wrapper, 'Open').trigger('click')
    await settle()
    expect({
      heading: item?.get('h3').text(),
      tracks: item?.get('[data-test="tracks"]').text(),
      duration: item?.get('[data-test="duration"]').text(),
      folder: item?.text().includes('Folder name'),
      download: [
        item?.get('a').attributes('href'),
        item?.get('a').attributes('aria-label'),
      ],
      cover: wrapper.get('[data-test="edition"] img').attributes('src'),
      opened: api.received.some(request => request.path === '/api/items/b7q2/open'),
      toast: wrapper.text().includes('The desktop opens the folder.'),
    }).toEqual({
      heading: 'Audiobook',
      tracks: '12',
      duration: '10 h 05 min',
      folder: true,
      download: ['files/b7q2?download=1', 'Download Audiobook as a ZIP archive'],
      cover: 'api/editions/10/cover',
      opened: true,
      toast: true,
    })
  })

  it('asks the server to open a file', async () => {
    const api = fake()
    const { wrapper } = await mountManager('/works/1')
    await button(wrapper, 'Open').trigger('click')
    await settle()
    expect([
      api.received.some(request => request.path === '/api/items/b7q2/open'),
      wrapper.text().includes('The desktop reader opens the file.'),
    ]).toEqual([true, true])
  })

  it('copies the absolute path of a file and confirms it', async () => {
    fake()
    const writeText = vi.fn(async () => {})
    vi.stubGlobal('isSecureContext', true)
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText },
    })
    const { wrapper } = await mountManager('/works/1')
    await wrapper.get('[data-test="copy-path"]').trigger('click')
    await settle()
    vi.unstubAllGlobals()
    expect([writeText.mock.calls, wrapper.get('[data-test="copied"]').text()]).toEqual([
      [['/srv/books/Spengler, Oswald - The Decline of the West (1926) [b7q2].epub']],
      'Copied the path /srv/books/Spengler, Oswald - The Decline of the West (1926) [b7q2].epub.',
    ])
  })

  it('reports a file that does not open', async () => {
    fake().on('POST', '/api/items/:item/open', () =>
      failure(404, 'the file does not exist'),
    )
    const { wrapper } = await mountManager('/works/1')
    await button(wrapper, 'Open').trigger('click')
    await settle()
    expect(wrapper.get('[data-test="item"] [role="alert"]').text()).toBe(
      'the file does not exist',
    )
  })

  it('lends a copy, and refuses a loan without a borrower', async () => {
    const api = fake()
    const { wrapper } = await mountManager('/works/1')
    await button(wrapper, 'Lend').trigger('submit')
    await settle()
    const refused = wrapper.get('[data-test="item"] [role="alert"]').text()
    await wrapper.get('#lend-k3m9-borrower').setValue('A. Reader')
    await wrapper.get('#lend-k3m9-due').setValue('2027-02-01')
    await wrapper.get('form.lend').trigger('submit')
    await settle()
    expect([refused, api.bodies('POST', '/api/items/k3m9/loans')]).toEqual([
      'Enter the borrower.',
      [{ borrower: 'A. Reader', loaned_at: localDate(), due_at: '2027-02-01' }],
    ])
  })

  it('returns a copy on loan', async () => {
    const api = fake(lentPage())
    const { wrapper } = await mountManager('/works/1')
    const lent = wrapper.findAll('[data-test="item"]')[1]?.text()
    await button(wrapper, 'Return').trigger('click')
    await settle()
    expect([
      lent?.includes('On loan') && lent.includes('Lent to A. Reader on 2026-12-01'),
      api.bodies('POST', '/api/loans/4/return'),
    ]).toEqual([true, [{ returned_at: localDate() }]])
  })

  it('saves the reading status through the work update, and refuses dates out of order', async () => {
    const api = fake()
    const { wrapper } = await mountManager('/works/1')
    await wrapper.get('#reading-finished').setValue('2026-11-01')
    await wrapper.get('form.reading').trigger('submit')
    await settle()
    const refused = api.bodies('PUT', '/api/works/1').length
    await wrapper.get('#reading-status').setValue('read')
    await wrapper.get('#reading-finished').setValue('2026-12-24')
    await wrapper.get('form.reading').trigger('submit')
    await settle()
    const [sent] = api.bodies('PUT', '/api/works/1')
    expect({
      refused,
      sent,
      saved: wrapper.text().includes('The reading status is saved.'),
    }).toMatchObject({
      refused: 0,
      sent: {
        preferred_title: 'Untergang des Abendlandes',
        contributions: [{ agent: 5, role: 'aut' }],
        reading: { status: 'read', started: '2026-12-01', finished: '2026-12-24' },
      },
      saved: true,
    })
  })

  it('edits the work in the review editor and saves it', async () => {
    const api = fake()
    const { wrapper } = await mountManager('/works/1')
    await button(wrapper, 'Edit').trigger('click')
    await settle()
    const editors = ['#work-title', '#edition-10-title', '#item-k3m9-field-condition']
    const shown = editors.map(selector => wrapper.find(selector).exists())
    const part = wrapper.find('#edition-10-part').exists()
    await wrapper.get('#work-title').setValue('Der Untergang des Abendlandes')
    await wrapper.get('#item-k3m9-notes').setValue('Foxed')
    await wrapper.get('form').trigger('submit')
    await settle()
    const [sent] = api.bodies('PUT', '/api/works/1/revision')
    expect({
      shown,
      part,
      sent,
      reading: wrapper.find('#reading-status').exists(),
    }).toMatchObject({
      shown: [true, true, true],
      part: false,
      sent: {
        work: {
          preferred_title: 'Der Untergang des Abendlandes',
          subjects: ['philosophy'],
        },
        editions: [
          { id: 10, items: [{ id: 'b7q2' }, { id: 'k3m9', item: { notes: 'Foxed' } }] },
        ],
      },
      reading: true,
    })
  })

  it('opens the editor at once when the link asks for edit mode', async () => {
    fake()
    const { wrapper } = await mountManager('/works/1?edit=1')
    await settle()
    expect(wrapper.find('#work-title').exists()).toBe(true)
  })

  it('offers the four reading statuses and refuses a date on a work that is not read', async () => {
    const api = fake()
    const { wrapper } = await mountManager('/works/1')
    const options = wrapper.findAll('#reading-status option').map(option => option.text())
    await wrapper.get('#reading-status').setValue('not_read')
    await wrapper.get('form.reading').trigger('submit')
    await settle()
    expect({ options, sent: api.bodies('PUT', '/api/works/1').length }).toEqual({
      options: ['Not read', 'Reading', 'Read', 'Abandoned'],
      sent: 0,
    })
  })

  it('cancels an edit without saving, and lists the problems of a draft', async () => {
    const api = fake()
    const { wrapper } = await mountManager('/works/1')
    await button(wrapper, 'Edit').trigger('click')
    await settle()
    await wrapper.get('#work-title').setValue(' ')
    await wrapper.get('form').trigger('submit')
    await settle()
    const problems = wrapper.get('[data-test="problems"]').text()
    await button(wrapper, 'Cancel').trigger('click')
    await settle()
    expect({
      problems: problems.includes('The work has no preferred title.'),
      sent: api.bodies('PUT', '/api/works/1/revision'),
      editing: wrapper.find('#work-title').exists(),
    }).toEqual({ problems: true, sent: [], editing: false })
  })

  it('deletes the work after a confirmation that lists its files, and returns to the library', async () => {
    const api = fake()
    const { wrapper, router } = await mountManager('/works/1')
    await button(wrapper, 'Delete work').trigger('click')
    await settle()
    const listed = [...dialog().querySelectorAll('[data-test="trash-files"] li')].map(
      item => item.textContent,
    )
    dialogButton('Delete').click()
    await settle()
    expect({
      listed,
      deleted: api.received
        .filter(request => request.method === 'DELETE')
        .map(request => request.path),
      path: router.currentRoute.value.path,
    }).toEqual({
      listed: ['Spengler, Oswald - The Decline of the West (1926) [b7q2].epub'],
      deleted: ['/api/works/1'],
      path: '/library',
    })
  })

  it('keeps the work when the confirmation is cancelled', async () => {
    const api = fake()
    const { wrapper, router } = await mountManager('/works/1')
    await button(wrapper, 'Delete work').trigger('click')
    await settle()
    dialogButton('Cancel').click()
    await settle()
    expect([
      api.received.some(request => request.method === 'DELETE'),
      router.currentRoute.value.path,
    ]).toEqual([false, '/works/1'])
  })

  it('deletes one item after a confirmation that lists its file, or no file for a copy', async () => {
    const api = fake()
    const { wrapper } = await mountManager('/works/1')
    const texts: string[] = []
    for (const index of [0, 1]) {
      await wrapper
        .findAll('[data-test="item"]')
        [index]?.findAll('button')
        .find(candidate => candidate.text().startsWith('Delete'))
        ?.trigger('click')
      await settle()
      texts.push(dialog().textContent)
      dialogButton('Delete').click()
      await settle()
    }
    expect({
      file: texts[0]?.includes('This file moves to the Trash:'),
      copy: texts[1]?.includes('No file moves to the Trash.'),
      deleted: api.received
        .filter(request => request.method === 'DELETE')
        .map(request => request.path),
    }).toEqual({
      file: true,
      copy: true,
      deleted: ['/api/items/b7q2', '/api/items/k3m9'],
    })
  })

  it('reports a work that is not deleted', async () => {
    fake().on('DELETE', '/api/works/:id', () =>
      failure(500, 'moving a file to the Trash'),
    )
    const { wrapper, router } = await mountManager('/works/1')
    await button(wrapper, 'Delete work').trigger('click')
    await settle()
    dialogButton('Delete').click()
    await settle()
    expect([
      wrapper.get('.work [role="alert"]').text(),
      router.currentRoute.value.path,
    ]).toEqual(['The work was not deleted: moving a file to the Trash', '/works/1'])
  })

  it('reports a work that does not load', async () => {
    fake().on('GET', '/api/works/:id/page', () => failure(404, 'the work does not exist'))
    const { wrapper } = await mountManager('/works/9')
    expect(wrapper.get('[role="alert"]').text()).toContain('the work does not exist')
  })
})
