import { describe, expect, it } from 'vitest'

import { isRole, roleLabel, roleLevel, rolesOf } from '../../../src/lib/catalogue/roles'

import type { Role } from '../../../src/api/generated/types.gen'
import type { Level } from '../../../src/lib/catalogue/roles'

describe('roles', () => {
  it('lists the work roles and every other role for the edition', () => {
    const work = rolesOf('work').map(({ role }) => role)
    const edition = rolesOf('edition').map(({ role }) => role)
    expect({
      work,
      editionCount: edition.length,
      overlap: work.filter(role => edition.includes(role)),
    }).toEqual({
      work: ['aut', 'att', 'dub', 'com'],
      editionCount: 15,
      overlap: [],
    })
  })

  it.each<[Role, string, Level]>([
    ['trl', 'Translator', 'edition'],
    ['com', 'Compiler', 'work'],
    ['win', 'Writer of introduction', 'edition'],
  ])('%s is %s at the %s', (role, label, level) => {
    expect([roleLabel(role), roleLevel(role)]).toEqual([label, level])
  })

  it.each([
    ['aut', true],
    ['fmo', true],
    ['ctb', false],
    ['toString', false],
    ['', false],
  ])('%j is a role: %s', (value, expected) => {
    expect(isRole(value)).toBe(expected)
  })
})
