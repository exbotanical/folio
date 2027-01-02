/** What copying text reads: the Clipboard API where the page may use it, and the document. */
export interface ClipboardEnvironment {
  clipboard: Pick<Clipboard, 'writeText'> | undefined
  document: Document
}

/**
 * Copies `text` to the clipboard through the Clipboard API, or, where the page may not use it,
 * as on a page served over plain HTTP from another machine, through a selected text area and
 * the copy command. Resolves whether the text was copied.
 */
export async function copyText(
  text: string,
  environment: ClipboardEnvironment,
): Promise<boolean> {
  if (environment.clipboard) {
    const copied = await environment.clipboard
      .writeText(text)
      .then(() => true)
      .catch(() => false)
    if (copied) {
      return true
    }
  }
  const { document } = environment
  const area = document.createElement('textarea')
  area.value = text
  area.setAttribute('readonly', '')
  area.style.position = 'fixed'
  area.style.opacity = '0'
  document.body.append(area)
  area.select()
  const copied = document.execCommand('copy')
  area.remove()
  return copied
}

/** The environment of the page. */
export function pageClipboard(): ClipboardEnvironment {
  return {
    clipboard: globalThis.isSecureContext ? navigator.clipboard : undefined,
    document,
  }
}
