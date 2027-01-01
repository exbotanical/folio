import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, describe, expect, it, vi } from 'vitest'

import BarcodeScanner from '../../../src/capture/scan/BarcodeScanner.vue'

import type { BarcodeReader, DetectedBarcode } from '../../../src/capture/scan/detector'

afterEach(() => {
  vi.useRealTimers()
})

/** A reader that finds the barcodes of each frame in turn, then none. */
function reader(frames: DetectedBarcode[][]): BarcodeReader {
  return { detect: async () => frames.shift() ?? [] }
}

function camera(): Pick<MediaDevices, 'getUserMedia'> {
  return {
    getUserMedia: async () => {
      const stream = new MediaStream()
      stream.getTracks = () => []
      return stream
    },
  }
}

describe('BarcodeScanner', () => {
  it('emits the first ISBN that the camera shows and closes the camera', async () => {
    vi.useFakeTimers()
    const wrapper = mount(BarcodeScanner, {
      props: {
        reader: reader([
          [{ rawValue: '5012345678900' }],
          [{ rawValue: '9780195066340' }],
        ]),
        media: camera(),
      },
    })
    await wrapper.get('button').trigger('click')
    await flushPromises()
    const opened = wrapper.find('video').exists()
    await vi.advanceTimersByTimeAsync(500)
    expect({
      opened,
      detected: wrapper.emitted('detected'),
      closed: !wrapper.find('video').exists(),
    }).toEqual({ opened: true, detected: [['9780195066340']], closed: true })
  })

  it('closes the camera when stopped', async () => {
    const wrapper = mount(BarcodeScanner, {
      props: { reader: reader([]), media: camera() },
    })
    await wrapper.get('button').trigger('click')
    await flushPromises()
    await wrapper.get('.camera button').trigger('click')
    expect(wrapper.find('video').exists()).toBe(false)
  })

  it.each([
    [
      'a camera that does not start',
      {
        getUserMedia: async () => {
          throw new Error('denied')
        },
      },
    ],
    ['no camera', undefined],
  ])('reports %s', async (_, media) => {
    const wrapper = mount(BarcodeScanner, { props: { reader: reader([]), media } })
    await wrapper.get('button').trigger('click')
    await flushPromises()
    expect([
      wrapper.find('[role="alert"]').exists(),
      wrapper.find('video').exists(),
    ]).toEqual([true, false])
  })

  it('offers typing without a detector', () => {
    const wrapper = mount(BarcodeScanner, { props: { reader: null, media: camera() } })
    expect([
      wrapper.find('[data-test="no-detector"]').exists(),
      wrapper.find('button').exists(),
    ]).toEqual([true, false])
  })
})
