import { flushPromises, mount } from '@vue/test-utils'
import { createPinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'

import CaptureApp from '../../src/capture/CaptureApp.vue'
import { useCaptureStore } from '../../src/capture/stores/capture'
import { fieldsOf } from '../../src/lib/fields/owners'
import { captureServices } from '../support/capture'
import { FIELDS } from '../support/data'

let started: null | ReturnType<typeof useCaptureStore> = null

afterEach(() => {
  started?.stop()
  document.body.innerHTML = ''
})

async function app(offline = false) {
  const pinia = createPinia()
  const fake = await captureServices(fieldsOf(FIELDS, 'physical'))
  fake.server.offline = offline
  const store = useCaptureStore(pinia)
  started = store
  await store.start(fake.services)
  const wrapper = mount(CaptureApp, {
    attachTo: document.body,
    props: { reader: null, media: undefined },
    global: { plugins: [pinia] },
  })
  await flushPromises()
  return { ...fake, store, wrapper }
}

async function photo(
  wrapper: Awaited<ReturnType<typeof app>>['wrapper'],
  selector: string,
) {
  const input = wrapper.get<HTMLInputElement>(selector)
  Object.defineProperty(input.element, 'files', {
    configurable: true,
    value: [new File([new Uint8Array([1, 2, 3])], 'cover.jpg', { type: 'image/jpeg' })],
  })
  return input.trigger('change')
}

describe('CaptureApp', () => {
  it('shows the persistence warning, the copy fields, and the typed-ISBN fallback', async () => {
    const { wrapper } = await app()
    expect({
      warning: wrapper.find('[data-test="persistence-warning"]').exists(),
      fields: wrapper.findAll('.field-list [data-test="field"]').length,
      fallback: wrapper.find('[data-test="no-detector"]').exists(),
      pending: wrapper
        .get('[data-test="pending"]')
        .text()
        .startsWith('No captures wait to upload.'),
    }).toEqual({
      warning: true,
      fields: 4,
      fallback: true,
      pending: true,
    })
  })

  it('reports an owned ISBN', async () => {
    const { wrapper } = await app()
    await vi.waitFor(async () => {
      await wrapper.get('#capture-isbn').setValue('0-19-506634-0')
      expect(wrapper.get('[data-test="owned"]').text()).toContain(
        'The Decline of the West',
      )
    })
  })

  it('queues a capture with its photos and fields offline, counts it, and clears the form', async () => {
    const { wrapper, server, store } = await app(true)
    await wrapper.get('#capture-isbn').setValue('9780195066340')
    await photo(wrapper, '#capture-cover')
    await wrapper.get('#capture-field-condition').setValue('fine')
    await wrapper.get('form').trigger('submit')
    await vi.waitFor(() => {
      expect(wrapper.find('[data-test="sync-failure"]').exists()).toBe(true)
    })
    const [queued] = store.captures
    expect({
      pending: wrapper.get('[data-test="pending"]').text(),
      listed: wrapper.findAll('[data-test="queued"]').length,
      isbn: wrapper.get<HTMLInputElement>('#capture-isbn').element.value,
      queued: [queued?.isbn, queued?.photos.map(photo => photo.kind), queued?.fields],
      uploads: server.uploads,
    }).toEqual({
      pending: '1 capture waits to upload.',
      listed: 1,
      isbn: '',
      queued: ['9780195066340', ['cover'], { condition: 'fine' }],
      uploads: 1,
    })
  })

  it('fills the details and the cover from the ISBN lookup and queues the edited values', async () => {
    const { wrapper, store, lookup } = await app(true)
    await wrapper.get('#capture-isbn').setValue('0-19-506634-0')
    await vi.waitFor(() => {
      expect(wrapper.get('[data-test="lookup"]').attributes('data-state')).toBe('filled')
    })
    const value = (id: string) => wrapper.get<HTMLInputElement>(id).element.value
    const filled = {
      title: value('#capture-title'),
      creators: value('#capture-creators'),
      year: value('#capture-year'),
      marked: wrapper.findAll('.details [data-changed]').length,
      cover: wrapper.get('.preview').text().includes('From the ISBN lookup'),
    }
    await wrapper.get('#capture-title').setValue('The Decline of the West, abridged')
    const marked = wrapper.findAll('.details [data-changed]').length
    await wrapper.get('form').trigger('submit')
    await vi.waitFor(() => {
      expect(store.captures).toHaveLength(1)
    })
    const [queued] = store.captures
    expect({
      isbns: lookup.isbns,
      filled,
      marked,
      details: queued?.details,
      photos: queued?.photos.map(photo => [photo.kind, photo.type]),
    }).toEqual({
      isbns: ['9780195066340'],
      filled: {
        title: 'The Decline of the West',
        creators: 'Oswald Spengler',
        year: '1991',
        marked: 4,
        cover: true,
      },
      marked: 3,
      details: {
        title: 'The Decline of the West, abridged',
        subtitle: null,
        creators: ['Oswald Spengler'],
        publisher: 'Oxford University Press',
        year: 1991,
      },
      photos: [['cover', 'image/jpeg']],
    })
  })

  it('keeps a title typed before the lookup', async () => {
    const { wrapper } = await app()
    await wrapper.get('#capture-title').setValue('My copy')
    await wrapper.get('#capture-isbn').setValue('9780195066340')
    await vi.waitFor(() => {
      expect(wrapper.get('[data-test="lookup"]').attributes('data-state')).toBe('filled')
    })
    expect([
      wrapper.get<HTMLInputElement>('#capture-title').element.value,
      wrapper.get<HTMLInputElement>('#capture-publisher').element.value,
    ]).toEqual(['My copy', 'Oxford University Press'])
  })

  it.each(['missing', 'unreachable'] as const)(
    'leaves the details empty with a notice when the lookup is %s',
    async status => {
      const { wrapper, lookup } = await app()
      lookup.result = { status }
      await wrapper.get('#capture-isbn').setValue('9780195066340')
      await vi.waitFor(() => {
        expect(wrapper.get('[data-test="lookup"]').attributes('data-state')).toBe(status)
      })
      expect([
        wrapper.get<HTMLInputElement>('#capture-title').element.value,
        wrapper.find('.preview').exists(),
        wrapper.get('[data-test="lookup"]').text().includes('by hand'),
      ]).toEqual(['', false, true])
    },
  )

  it.each([
    ['an invalid ISBN', '9780195066341'],
    ['neither an ISBN, a title, nor a photo', ''],
  ])('refuses a capture with %s', async (_, isbn) => {
    const { wrapper, store } = await app()
    await wrapper.get('#capture-isbn').setValue(isbn)
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect([wrapper.find('[role="alert"]').exists(), store.pending]).toEqual([true, 0])
  })

  it('refuses a capture with an invalid copy field', async () => {
    const { wrapper, store } = await app()
    await wrapper.get('#capture-isbn').setValue('9780195066340')
    await wrapper.get('#capture-field-price').setValue('12')
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(store.pending).toBe(0)
  })

  it('offers to discard a capture that the server refused', async () => {
    const { wrapper, server, store } = await app()
    server.refuse = 422
    await photo(wrapper, '#capture-title-page')
    await wrapper.get('form').trigger('submit')
    await vi.waitFor(() => {
      expect(wrapper.find('[data-test="queued"] button').exists()).toBe(true)
    })
    await wrapper.get('[data-test="queued"] button').trigger('click')
    await flushPromises()
    expect(store.pending).toBe(0)
  })

  it('previews a photo and removes it', async () => {
    const { wrapper } = await app()
    await photo(wrapper, '#capture-cover')
    const previewed = wrapper.find('.preview img').exists()
    await wrapper.get('.preview button').trigger('click')
    expect([previewed, wrapper.find('.preview').exists()]).toEqual([true, false])
  })
})

describe('CaptureApp before the queue opens', () => {
  it('offers no form', () => {
    const wrapper = mount(CaptureApp, {
      props: { reader: null, media: undefined },
      global: { plugins: [createPinia()] },
    })
    expect(wrapper.find('form').exists()).toBe(false)
  })
})
