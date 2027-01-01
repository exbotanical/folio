import { afterEach, describe, expect, it } from 'vitest'

import { failure, FakeApi, json } from '../../support/api'
import { entry, FIELDS } from '../../support/data'
import { mountManager, settle } from '../../support/manager'

import type { IntakeEntryView } from '../../../src/api/generated/types.gen'

afterEach(() => {
  document.body.innerHTML = ''
})

function fake(created: IntakeEntryView): FakeApi {
  return new FakeApi()
    .on('GET', '/api/settings/fields', () => json(FIELDS))
    .on('POST', '/api/intake/physical', () => json(created, 201))
    .on('GET', '/api/intake/:id', () => json(created))
    .on('GET', '/api/settings/genres', () => json({ subjects: [] }))
    .on('GET', '/api/settings/forms', () =>
      json({ monograph_fallback: 'treatise', vocabulary: [] }),
    )
    .install()
}

async function enter(isbn: string) {
  const mounted = await mountManager('/physical')
  await mounted.wrapper.get('#physical-isbn').setValue(isbn)
  await mounted.wrapper.get('form').trigger('submit')
  await settle()
  return mounted
}

describe('PhysicalView', () => {
  it('records the scanned ISBN with the copy fields and opens the review', async () => {
    const api = fake(entry({ id: 12, source: 'capture', path: null }))
    const mounted = await mountManager('/physical')
    const { wrapper, router } = mounted
    await wrapper.get('#physical-field-condition').setValue('fine')
    await wrapper.get('#physical-isbn').setValue('978-0-19-506634-0')
    await wrapper.get('form').trigger('submit')
    await settle()
    expect({
      sent: api.bodies('POST', '/api/intake/physical'),
      path: router.currentRoute.value.path,
    }).toEqual({
      sent: [{ isbn: '9780195066340', fields: { condition: 'fine' }, notes: null }],
      path: '/intake/12',
    })
  })

  it('stays on the form for an entry that no source identified', async () => {
    fake(entry({ id: 13, proposal: null, status: 'review', error: 'no source has it' }))
    const { wrapper, router } = await enter('0195066340')
    expect({
      path: router.currentRoute.value.path,
      recorded: wrapper.find('[data-test="recorded"]').exists(),
      isbn: wrapper.get<HTMLInputElement>('#physical-isbn').element.value,
    }).toEqual({ path: '/physical', recorded: true, isbn: '' })
  })

  it.each(['9780195066341', 'abc'])(
    'refuses the invalid ISBN %j without a request',
    async isbn => {
      const api = fake(entry())
      const { wrapper } = await enter(isbn)
      expect({
        sent: api.bodies('POST', '/api/intake/physical').length,
        invalid: wrapper.get('#physical-isbn').attributes('aria-invalid'),
      }).toEqual({ sent: 0, invalid: 'true' })
    },
  )

  it('refuses invalid copy fields without a request', async () => {
    const api = fake(entry())
    const { wrapper } = await mountManager('/physical')
    await wrapper.get('#physical-field-price').setValue('12')
    await wrapper.get('#physical-isbn').setValue('9780195066340')
    await wrapper.get('form').trigger('submit')
    await settle()
    expect(api.bodies('POST', '/api/intake/physical')).toEqual([])
  })

  it('shows the error of a refused entry', async () => {
    fake(entry()).on('POST', '/api/intake/physical', () =>
      failure(422, 'not a valid ISBN'),
    )
    const { wrapper } = await enter('9780195066340')
    expect(wrapper.find('[role="alert"]').exists()).toBe(true)
  })
})
