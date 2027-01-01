import { describe, expect, it } from 'vitest'

import { createBarcodeReader } from '../../../src/capture/scan/detector'

describe('createBarcodeReader', () => {
  it('reads EAN-13 barcodes with the browser detector', () => {
    const formats: string[][] = []
    class BarcodeDetector {
      constructor(options: { formats: string[] }) {
        formats.push(options.formats)
      }

      readonly found: { rawValue: string }[] = []

      async detect(): Promise<{ rawValue: string }[]> {
        return this.found
      }
    }
    expect([
      createBarcodeReader({ BarcodeDetector }) instanceof BarcodeDetector,
      formats,
    ]).toEqual([true, [['ean_13']]])
  })

  it('has no reader in a browser without a detector', () => {
    expect(createBarcodeReader({})).toBeNull()
  })
})
