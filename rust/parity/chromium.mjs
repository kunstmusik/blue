import { readFileSync } from 'node:fs';

const target = new URL('../target/', import.meta.url);

export async function withChromium(run) {
  const { chromium } = await import('playwright');
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    // Serve exactly the generated ES module, its WASM and the shared test driver.
    // Playwright fulfills these requests in memory. No local server or file URLs.
    const files = new Map([
      ['/exercise.mjs', new URL('exercise.mjs', import.meta.url)],
      ['/js/index.mjs', new URL('../js/index.mjs', import.meta.url)],
      ['/blue_data_wasm.js', new URL('web/blue_data_wasm.js', target)],
      ['/blue_data_wasm_bg.wasm', new URL('web/blue_data_wasm_bg.wasm', target)],
    ]);
    await page.route('**/*', (route) => {
      const path = new URL(route.request().url()).pathname;
      if (path === '/')
        return route.fulfill({
          contentType: 'text/html',
          body: '<!doctype html><title>Blue data parity</title>',
        });
      const file = files.get(path);
      if (!file) return route.abort();
      return route.fulfill({
        contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript',
        body: readFileSync(file),
      });
    });
    await page.goto('https://blue.test/');
    return await run(page);
  } finally {
    await browser.close();
  }
}
