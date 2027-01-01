import { describe, expect, it } from 'vitest'

import { THEMES } from '../../src/lib/theme/appearance'
import tokens from '../../src/styles/tokens.css?raw'
import {
  CONTRAST_PAIRS,
  contrastRatio,
  parseOklch,
  tokenBlocks,
  TONES,
} from '../support/contrast'

import type { Oklch, TokenBlock } from '../support/contrast'

const BLOCKS = tokenBlocks(tokens)

function token(block: TokenBlock, name: string): Oklch {
  const value = block.tokens.get(name)
  if (value === undefined) {
    throw new Error(`${block.theme} ${block.appearance} has no --${name}`)
  }
  return value
}

const reference = BLOCKS[0]

describe('tokens', () => {
  it('computes white on black as 21:1', () => {
    expect(contrastRatio(parseOklch('1 0 0'), parseOklch('0 0 0'))).toBeCloseTo(21, 2)
  })

  it('defines every theme in a light and a dark appearance', () => {
    expect(BLOCKS.map(block => `${block.theme} ${block.appearance}`).sort()).toEqual(
      THEMES.flatMap(theme => [`${theme.value} dark`, `${theme.value} light`]).sort(),
    )
  })

  it.each(BLOCKS)('$theme $appearance defines every token', block => {
    expect([...block.tokens.keys()].sort()).toEqual(
      [...(reference?.tokens.keys() ?? [])].sort(),
    )
  })

  it.each(
    BLOCKS.flatMap(block =>
      CONTRAST_PAIRS.map(([fg, bg, min]) => ({
        theme: block.theme,
        appearance: block.appearance,
        block,
        fg,
        bg,
        min,
      })),
    ),
  )('$theme $appearance: --$fg on --$bg reaches $min:1', ({ block, fg, bg, min }) => {
    expect(contrastRatio(token(block, fg), token(block, bg))).toBeGreaterThanOrEqual(min)
  })

  it.each(BLOCKS)('$theme $appearance gives each status its own colour', block => {
    const colours = TONES.map(name => {
      const { l, c, h } = token(block, name)
      return `${String(l)} ${String(c)} ${String(h)}`
    })
    expect(new Set(colours).size).toBe(TONES.length)
  })
})
