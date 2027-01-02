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

/** The theme and mode that a request body names. */
function selection(body: unknown): { theme?: string; mode?: string } {
  if (typeof body !== 'object' || body === null) {
    return {}
  }
  return {
    ...('theme' in body && typeof body.theme === 'string' ? { theme: body.theme } : {}),
    ...('mode' in body && typeof body.mode === 'string' ? { mode: body.mode } : {}),
  }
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
        'History--Philosophy',
        '–',
        'CB3-482',
      ],
      forms: ['Novel', 'novel', 'Novels', 'Fiction', 'novel', 'LCC P or none'],
    })
  })

  it('lists the themes, saves the mode and the theme, and applies them', async () => {
    let view = {
      theme: 'default',
      mode: 'system',
      themes: [
        {
          id: 'default',
          name: 'Default',
          appearances: ['light', 'dark'],
          valid: true,
          error: null,
          warnings: [],
        },
        {
          id: 'night',
          name: 'Night',
          appearances: ['dark'],
          valid: true,
          error: null,
          warnings: [
            'badge_bg in the dark table is not a token folio knows and is ignored',
          ],
        },
        {
          id: 'broken',
          name: 'broken',
          appearances: [],
          valid: false,
          error: 'the dark table has no bg',
          warnings: [],
        },
      ],
    }
    const api = new FakeApi()
      .on('GET', '/api/appearance', () => json(view))
      .on('PUT', '/api/appearance', (_, body) => {
        view = { ...view, ...selection(body) }
        return json(view)
      })
      .on(
        'GET',
        '/api/appearance/theme.css',
        () => new Response(':root {}', { headers: { etag: '"1"' } }),
      )
      .install()
    const { wrapper } = await mountManager('/settings')
    await wrapper.get('input[name="appearance"][value="dark"]').setValue(true)
    await settle()
    await wrapper.get('input[name="theme"][value="night"]').setValue(true)
    await settle()
    expect({
      appearance: document.documentElement.dataset.appearance,
      saved: api.bodies('PUT', '/api/appearance'),
      broken: wrapper.get('input[name="theme"][value="broken"]').attributes('disabled'),
      notes: [
        wrapper
          .get('[data-test="theme-broken"]')
          .text()
          .includes('Invalid: the dark table has no bg'),
        wrapper
          .get('[data-test="theme-night"]')
          .text()
          .includes(
            'badge_bg in the dark table is not a token folio knows and is ignored',
          ),
      ],
    }).toEqual({
      appearance: 'dark',
      saved: [{ mode: 'dark' }, { theme: 'night' }],
      broken: '',
      notes: [true, true],
    })
  })

  it('reports settings that do not load', async () => {
    new FakeApi().on('GET', '/api/settings/fields', () => failure(500)).install()
    const { wrapper } = await mountManager('/settings')
    await tab(wrapper, 'Fields')
    expect(wrapper.find('[role="alert"]').exists()).toBe(true)
  })
})
