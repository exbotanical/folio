import { defineConfig } from '@hey-api/openapi-ts'

const pascal = (word: string) =>
  word
    .split(/[-_]/)
    .map(part => part.charAt(0).toUpperCase() + part.slice(1))
    .join('')

// The server's handler names repeat across resources, so each function is named by its method
// and path instead: `GET /api/intake/{id}` is `getIntakeById`.
function operationName(method: string, path: string): string {
  const segments = path
    .split('/')
    .filter(segment => segment !== '' && segment !== 'api')
    .map(segment =>
      segment.startsWith('{') ? `By${pascal(segment.slice(1, -1))}` : pascal(segment),
    )
  return `${method}${segments.join('')}`
}

export default defineConfig({
  input: './openapi.json',
  output: 'src/api/generated',
  plugins: [
    '@hey-api/typescript',
    {
      name: '@hey-api/sdk',
      operations: {
        nesting: operation => [operationName(operation.method, operation.path)],
      },
    },
  ],
})
