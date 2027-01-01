import { afterEach, describe, expect, it } from 'vitest'

import { failure, FakeApi, json } from '../../support/api'
import { FIELDS, FORMS, GENRES } from '../../support/data'
import { mountManager, settle } from '../../support/manager'

afterEach(() => {
  document.body.innerHTML = ''
})

function rows(
  wrapper: Awaited<ReturnType<typeof mountManager>>['wrapper'],
  table: string,
) {
  return wrapper
    .findAll(`[data-test="${table}"] tbody tr`)
    .map(row => row.findAll('th, td').map(cell => cell.text()))
}

async function tab(
  wrapper: Awaited<ReturnType<typeof mountManager>>['wrapper'],
  name: string,
) {
  await wrapper
    .findAll('[role="tab"]')
    .find(trigger => trigger.text() === name)
    ?.trigger('mousedown', { button: 0 })
  await settle()
}

describe('SettingsView', () => {
  it('shows the fields, the subject tree with its rules, and the form vocabulary', async () => {
    new FakeApi()
      .on('GET', '/api/settings/fields', () => json(FIELDS))
      .on('GET', '/api/settings/genres', () => json(GENRES))
      .on('GET', '/api/settings/forms', () => json(FORMS))
      .install()
    const { wrapper } = await mountManager('/settings')
    await tab(wrapper, 'Fields')
    const fields = rows(wrapper, 'fields')
    await tab(wrapper, 'Subjects')
    const genres = rows(wrapper, 'genres')
    await tab(wrapper, 'Forms')
    const forms = rows(wrapper, 'forms')
    expect({
      condition: fields[0],
      disabled: fields[4]?.at(-1),
      genres: genres[1],
      forms: forms[1],
    }).toEqual({
      condition: [
        'condition',
        'Condition',
        'Physical copies',
        'enum',
        'fine; near fine; good',
        'Yes',
      ],
      disabled: 'No',
      genres: [
        'Philosophy of History & Culture',
        'philosophy/history-culture',
        'CB3-482',
        'History--Philosophy',
      ],
      forms: ['Novel', 'novel', 'Novels', 'Fiction', '–'],
    })
  })

  it('stores the appearance and the theme in the browser and applies them', async () => {
    localStorage.clear()
    new FakeApi().install()
    const { wrapper } = await mountManager('/settings')
    const before = [
      document.documentElement.dataset.theme,
      document.documentElement.dataset.appearance,
    ]
    await wrapper.get('input[name="appearance"][value="dark"]').setValue(true)
    await wrapper.get('input[name="theme"][value="liner_notes"]').setValue(true)
    expect({
      before: before[0],
      after: [
        document.documentElement.dataset.theme,
        document.documentElement.dataset.appearance,
      ],
      stored: [
        localStorage.getItem('folio.theme'),
        localStorage.getItem('folio.appearance'),
      ],
    }).toEqual({
      before: 'studio',
      after: ['liner_notes', 'dark'],
      stored: ['liner_notes', 'dark'],
    })
  })

  it('reports settings that do not load', async () => {
    new FakeApi().on('GET', '/api/settings/fields', () => failure(500)).install()
    const { wrapper } = await mountManager('/settings')
    await tab(wrapper, 'Fields')
    expect(wrapper.find('[role="alert"]').exists()).toBe(true)
  })
})
