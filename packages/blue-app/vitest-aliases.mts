import { resolve } from 'node:path';

// Keep app tests on the current workspace sources, including the packages' public subpaths.
// Vite tries prefix matches in order, so the more specific entries come first.
export const testAliases = {
  '@': resolve(import.meta.dirname, 'src/renderer'),
  '@blue/data/test-support/audio-fixtures': resolve(
    import.meta.dirname,
    '../blue-data/src/test-support/audio-fixtures.ts',
  ),
  '@blue/data/test-support': resolve(
    import.meta.dirname,
    '../blue-data/src/test-support/csd-comparison.ts',
  ),
  '@blue/data': resolve(import.meta.dirname, '../blue-data/src/index.ts'),
  '@blue/engine-client/capabilities': resolve(
    import.meta.dirname,
    '../blue-engine-client/src/capabilities.ts',
  ),
  '@blue/engine-client': resolve(import.meta.dirname, '../blue-engine-client/src/index.ts'),
};
