import { fileURLToPath, URL } from 'node:url'

import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vitest/config'

const path = (relative: string) => fileURLToPath(new URL(relative, import.meta.url))

// The name of the service worker, which a browser finds at one fixed path of the app.
const WORKER = 'sw'

// Each app builds on its own, with `--mode manager` or `--mode capture`, into its own directory,
// so that no hashed file of one app is part of the other's build. The capture app adds its
// service worker as a second entry.
const apps = {
  manager: {
    root: path('./'),
    outDir: path('./dist/manager'),
    input: { index: path('./index.html') },
  },
  capture: {
    root: path('./capture'),
    outDir: path('./dist/capture'),
    input: {
      index: path('./capture/index.html'),
      [WORKER]: path('./src/capture/worker/sw.ts'),
    },
  },
}

export default defineConfig(({ mode }) => {
  const app = mode === 'capture' ? apps.capture : apps.manager
  return {
    root: app.root,
    // The built pages load their files relative to the page's base element, which the server
    // sets to the path prefix that a reverse proxy serves the app under.
    base: './',
    plugins: [vue()],
    build: {
      outDir: app.outDir,
      emptyOutDir: true,
      rolldownOptions: {
        input: app.input,
        output: {
          entryFileNames: chunk =>
            chunk.name === WORKER ? `${WORKER}.js` : 'assets/[name]-[hash].js',
        },
      },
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
      root: path('./'),
      environment: 'happy-dom',
      include: ['test/**/*.test.ts'],
      // The contrast test reads the token stylesheet, which Vitest otherwise empties.
      css: { include: [/\/styles\/tokens\.css/] },
      coverage: {
        provider: 'v8',
        include: ['src/**/*.{ts,vue}'],
        exclude: [
          'src/**/main.ts',
          'src/env.d.ts',
          'src/api/generated/**',
          'src/capture/worker/sw.ts',
        ],
        thresholds: { lines: 90 },
      },
    },
  }
})
