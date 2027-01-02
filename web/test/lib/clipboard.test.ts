import { describe, expect, it, vi } from 'vitest'

import { copyText } from '../../src/lib/clipboard'

describe('copyText', () => {
  it('writes the text through the Clipboard API', async () => {
    const writeText = vi.fn(async () => {})
    const copied = await copyText('/books/a.pdf', { clipboard: { writeText }, document })
    expect([copied, writeText.mock.calls]).toEqual([true, [['/books/a.pdf']]])
  })

  it.each([
    ['without the Clipboard API', undefined],
    [
      'when the Clipboard API refuses',
      {
        writeText: async () => {
          throw new Error('denied')
        },
      },
    ],
  ])('copies through a selected text area %s', async (_, clipboard) => {
    let selected = ''
    const execCommand = vi.fn((command: string) => {
      selected = document.querySelector('textarea')?.value ?? ''
      return command === 'copy'
    })
    Object.defineProperty(document, 'execCommand', {
      configurable: true,
      value: execCommand,
    })
    const copied = await copyText('/books/b.epub', { clipboard, document })
    expect([copied, selected, document.querySelectorAll('textarea').length]).toEqual([
      true,
      '/books/b.epub',
      0,
    ])
  })
})
