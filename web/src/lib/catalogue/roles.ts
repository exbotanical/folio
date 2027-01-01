import type { Role } from '../../api/generated/types.gen'

/** The entity that a contribution belongs to. */
export type Level = 'edition' | 'work'

interface RoleInfo {
  label: string
  level: Level
}

// The MARC relator terms, with the level that the server files each role at: author,
// attributed name, dubious author, and compiler belong to the work.
const ROLES: Readonly<Record<Role, RoleInfo>> = {
  aut: { label: 'Author', level: 'work' },
  att: { label: 'Attributed name', level: 'work' },
  dub: { label: 'Dubious author', level: 'work' },
  com: { label: 'Compiler', level: 'work' },
  edc: { label: 'Editor of compilation', level: 'edition' },
  edt: { label: 'Editor', level: 'edition' },
  trl: { label: 'Translator', level: 'edition' },
  abr: { label: 'Abridger', level: 'edition' },
  win: { label: 'Writer of introduction', level: 'edition' },
  wpr: { label: 'Writer of preface', level: 'edition' },
  wfw: { label: 'Writer of foreword', level: 'edition' },
  waw: { label: 'Writer of afterword', level: 'edition' },
  ill: { label: 'Illustrator', level: 'edition' },
  pnc: { label: 'Penciller', level: 'edition' },
  ink: { label: 'Inker', level: 'edition' },
  clr: { label: 'Colorist', level: 'edition' },
  ltr: { label: 'Letterer', level: 'edition' },
  nrt: { label: 'Narrator', level: 'edition' },
  fmo: { label: 'Former owner', level: 'edition' },
}

export function roleLabel(role: Role): string {
  return ROLES[role].label
}

export function roleLevel(role: Role): Level {
  return ROLES[role].level
}

/** The roles of a level with their labels, in relator order. */
export function rolesOf(level: Level): { role: Role; label: string }[] {
  return Object.entries(ROLES).flatMap(([role, info]) =>
    isRole(role) && info.level === level ? [{ role, label: info.label }] : [],
  )
}

export function isRole(value: string): value is Role {
  return Object.hasOwn(ROLES, value)
}
