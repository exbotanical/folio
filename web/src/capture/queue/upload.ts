import { createCapture } from '../../api/generated/sdk.gen'

import type { QueuedCapture } from './queue'

/** Sends the capture and its photos as one multipart upload under the capture's UUID. */
export async function uploadCapture(capture: QueuedCapture): Promise<void> {
  await createCapture({
    body: {
      capture: {
        uuid: capture.uuid,
        isbn: capture.isbn,
        fields: capture.fields,
        notes: capture.notes,
        ...capture.details,
      },
      photo: capture.photos.map(photo => new Blob([photo.bytes], { type: photo.type })),
    },
    throwOnError: true,
  })
}
