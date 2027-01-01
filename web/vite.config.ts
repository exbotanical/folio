import { fileURLToPath, URL } from 'node:url'

import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vitest/config'

const path = (relative: string) => fileURLToPath(new URL(relative, import.meta.url))

// Each app builds on its own, with `--mode manager` or `--mode capture`, into its own directory,
// so that no hashed file of one app is part of the other's build.
const apps = {
  manager: { root: path('./'), outDir: path('./dist/manager') },
  capture: { root: path('./capture'), outDir: path('./dist/capture') },
}

export default defineConfig(({ mode }) => {
  const app = mode === 'capture' ? apps.capture : apps.manager
  return {
    root: app.root,
    plugins: [vue()],
    build: {
      outDir: app.outDir,
      emptyOutDir: true,
    },
    server: {
      host: '127.0.0.1',
      port: 5173,
      strictPort: true,
    },
    preview: {
      host: '127.0.0.1',
      port: 4173,
      strictPort: true,
    },
    test: {
      environment: 'happy-dom',
      include: ['test/**/*.test.ts'],
      coverage: {
        provider: 'v8',
        include: ['src/**/*.{ts,vue}'],
        exclude: ['src/**/main.ts', 'src/env.d.ts'],
        thresholds: { lines: 90 },
      },
    },
  }
})
