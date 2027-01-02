import { describe, expect, it } from 'vitest'

import {
  checkLabel,
  checkName,
  checkText,
  duplicateText,
  entryTitle,
  hasFinding,
  isOpen,
  originText,
  percent,
  photoUrl,
  sourceLabel,
  statusLabel,
  writeBlockText,
} from '../../../../src/manager/components/intake/describe'
import { draft, entry } from '../../../support/data'

import type {
  CheckOutcome,
  EntryCheck,
  IntakeStatus,
} from '../../../../src/api/generated/types.gen'

const untitled = { ...draft(), edition: { ...draft().edition, title_proper: ' ' } }

describe('entryTitle', () => {
  it.each([
    ['the draft title', entry(), 'The Decline of the West'],
    [
      'the file name without a draft title',
      entry({ proposal: { draft: untitled } }),
      'decline.epub',
    ],
    [
      'the ISBN of a capture',
      entry({
        source: 'capture',
        path: null,
        proposal: null,
        capture: { uuid: 'u', isbn: '9780195066340' },
      }),
      'ISBN 9780195066340',
    ],
    [
      'the id of a capture without an ISBN',
      entry({ source: 'capture', path: null, proposal: null, capture: { uuid: 'u' } }),
      'Capture 7',
    ],
  ])('is %s', (_, value, expected) => {
    expect(entryTitle(value)).toBe(expected)
  })
})

describe('originText', () => {
  it.each([
    [entry(), 'Inbox file /inbox/decline.epub'],
    [
      entry({ source: 'capture', capture: { uuid: 'u', isbn: '0195066340' } }),
      'Capture of ISBN 0195066340',
    ],
    [entry({ source: 'capture', capture: null }), 'Capture without an ISBN'],
  ])('names the origin of %#', (value, expected) => {
    expect(originText(value)).toBe(expected)
  })
})

describe('entry facts', () => {
  it.each<[IntakeStatus, boolean]>([
    ['pending', true],
    ['identified', true],
    ['review', true],
    ['applied', false],
    ['rejected', false],
  ])('a %s entry is open: %s', (status, open) => {
    expect(isOpen(entry({ status }))).toBe(open)
  })

  it('labels statuses, sources, write blocks, photos, and scores', () => {
    expect([
      statusLabel('review'),
      sourceLabel('loc'),
      writeBlockText('signed').length > 0,
      photoUrl(entry(), 1),
      percent(0.916),
    ]).toEqual(['Review', 'Library of Congress', true, 'api/intake/7/photos/1', '92%'])
  })
})

describe('check and duplicate texts', () => {
  const check = (outcome: CheckOutcome): EntryCheck => ({
    name: 'malware',
    outcome,
    detail: outcome === 'found' ? 'Eicar-Test-Signature' : 'clamscan is not installed',
    file: '/inbox/a.pdf',
    warning: null,
  })

  it.each<[CheckOutcome, string, string]>([
    ['clean', 'Clean', 'Every file passed.'],
    [
      'found',
      'Found',
      'It found Eicar-Test-Signature in /inbox/a.pdf, so the entry cannot be applied.',
    ],
    [
      'error',
      'Failed',
      'It failed on /inbox/a.pdf, so the entry cannot be applied until it runs: clamscan is not installed',
    ],
    [
      'skipped',
      'Skipped',
      'The configuration disables it, so the files were not checked.',
    ],
    ['unchecked', 'Not checked', 'It runs when the entry is identified or applied.'],
  ])('describes a %s check', (outcome, label, text) => {
    expect([checkLabel(outcome), checkText(check(outcome))]).toEqual([label, text])
  })

  it('names the checks and finds the entries with a finding', () => {
    expect([
      checkName('malware'),
      checkName('integrity'),
      hasFinding(entry({ checks: [check('found')] })),
      hasFinding(entry({ checks: [check('error')] })),
      duplicateText({
        item: 'b7q2',
        file: 'a.epub',
        format: 'epub',
        byte_size: 900,
        identical: false,
      }),
    ]).toEqual([
      'Malware check',
      'integrity',
      true,
      false,
      'Same edition and format as item b7q2, a.epub (EPUB, 900 B).',
    ])
  })
})
