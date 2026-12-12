import { defineConfig } from 'vite-plus';
import { resolve } from 'path';
import tailwindcss from '@tailwindcss/vite';
import { playwright } from 'vite-plus/test/browser-playwright';
import { testTags } from './test-tags.mts';

declare module 'vitest/browser' {
  interface BrowserCommands {
    pressPopoutKey(windowName: string, key: string): Promise<void>;
  }
}

export default defineConfig({
  plugins: [tailwindcss()],
  optimizeDeps: {
    include: [
      'dockview',
      '@tanstack/react-table',
      '@radix-ui/react-dropdown-menu',
      '@radix-ui/react-select',
      '@radix-ui/react-tooltip',
      'react-dom',
      'dnd-core',
      'react-dnd-html5-backend',
    ],
  },
  test: {
    // Vitest v4 compatibility: preserve mock call history.
    // Remove after tests no longer rely on calls from setup or earlier tests.
    // https://viteplus.dev/guide/vitest-v5#remove-unneeded-compatibility-settings
    // https://vitest.dev/guide/migration/#clearmocks-is-enabled-by-default
    clearMocks: false,
    tags: testTags,
    tagsFilter: ['!performance'],
    include: ['src/renderer/browser/**/*.browser.test.tsx'],
    globals: true,
    setupFiles: ['./vitest.setup.ts'],
    browser: {
      locators: {
        // Vitest v4 compatibility: keep partial, case-insensitive locator matching.
        // Remove after updating locators for full, case-sensitive matches.
        // https://viteplus.dev/guide/vitest-v5#remove-unneeded-compatibility-settings
        // https://vitest.dev/guide/migration/#locators-are-strict-by-default
        exact: false,
      },
      enabled: true,
      commands: {
        async pressPopoutKey({ context, page }, windowName: string, key: string) {
          for (const popout of context.pages()) {
            if (popout !== page && (await popout.evaluate(() => window.name)) === windowName) {
              await popout.keyboard.press(key);
              return;
            }
          }
          throw new Error(`Missing test popout "${windowName}"`);
        },
      },
      provider: playwright({
        launchOptions: {
          channel: process.env.BLUE_TEST_BROWSER_CHANNEL ?? 'chrome',
        },
      }),
      instances: [
        {
          browser: 'chromium',
          name: 'bsb-geometry',
          headless: true,
          fileParallelism: false,
          viewport: { width: 1280, height: 960 },
        },
      ],
    },
  },
  resolve: {
    dedupe: ['react', 'react-dom'],
    alias: {
      '@': resolve(import.meta.dirname, 'src/renderer'),
    },
  },
});
