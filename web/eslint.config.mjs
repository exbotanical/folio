import { fileURLToPath } from 'node:url'

import { includeIgnoreFile } from '@eslint/compat'
import exbotanical from '@exbotanical/eslint-config'

const gitignore = fileURLToPath(new URL('../.gitignore', import.meta.url))

export default exbotanical(
  { vue: true, typescript: { tsconfigPath: './tsconfig.app.json' } },
  includeIgnoreFile(gitignore),
  // `npm run generate` writes the client from openapi.json.
  { ignores: ['src/api/generated/**'] },
  // Vue escapes interpolated text; v-html would render a catalogue title as markup.
  { rules: { 'vue/no-v-html': 'error' } },
  // The API's field names are snake_case, as the Rust server names them.
  { rules: { camelcase: ['error', { properties: 'never', ignoreImports: true }] } },
)
