/** A barcode that a detector found in a frame. */
export interface DetectedBarcode {
  rawValue: string
}

/** The part of the Barcode Detection API that scanning uses. */
export interface BarcodeReader {
  detect: (source: ImageBitmapSource) => Promise<DetectedBarcode[]>
}

type BarcodeReaderConstructor = new (options: { formats: string[] }) => BarcodeReader

/** The barcode format of an ISBN: an EAN-13 that starts with 978 or 979. */
const FORMATS = ['ean_13']

/** A reader of ISBN barcodes, or `null` in a browser without `BarcodeDetector`. */
export function createBarcodeReader(scope: object = globalThis): BarcodeReader | null {
  const Detector: unknown = Reflect.get(scope, 'BarcodeDetector')
  return isConstructor(Detector) ? new Detector({ formats: FORMATS }) : null
}

function isConstructor(value: unknown): value is BarcodeReaderConstructor {
  return typeof value === 'function'
}
