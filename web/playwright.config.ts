import { defineConfig, devices } from '@playwright/test'

import { CAPTURE, MANAGER } from './e2e/urls'

const ci = process.env.CI !== undefined

export default defineConfig({
  testDir: './e2e',
  fullyParallel: true,
  forbidOnly: ci,
  retries: 0,
  reporter: ci
    ? [['github'], ['html', { open: 'never' }]]
    : [['list'], ['html', { open: 'never' }]],
  use: {
    testIdAttribute: 'data-test',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  // The built apps, whose API each test answers through page.route.
  webServer: [
    {
      command: 'npx vite preview --mode manager --port 4173 --strictPort',
      url: MANAGER,
      reuseExistingServer: false,
    },
    {
      command: 'npx vite preview --mode capture --port 4174 --strictPort',
      url: CAPTURE,
      reuseExistingServer: false,
    },
  ],
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
})
