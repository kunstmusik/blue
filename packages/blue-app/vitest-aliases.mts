import { resolve } from 'node:path';

// Only redirect public package entries with a known workspace source.
export const testAliases = [
  { find: '@', replacement: resolve(import.meta.dirname, 'src/renderer') },
  {
    find: /^@blue\/data$/,
    replacement: resolve(import.meta.dirname, '../blue-data/src/index.ts'),
  },
  {
    find: /^@blue\/data\/test-support$/,
    replacement: resolve(import.meta.dirname, '../blue-data/src/test-support/csd-comparison.ts'),
  },
  {
    find: /^@blue\/data\/test-support\/audio-fixtures$/,
    replacement: resolve(import.meta.dirname, '../blue-data/src/test-support/audio-fixtures.ts'),
  },
  {
    find: /^@blue\/engine-client$/,
    replacement: resolve(import.meta.dirname, '../blue-engine-client/src/index.ts'),
  },
  {
    find: /^@blue\/engine-client\/capabilities$/,
    replacement: resolve(import.meta.dirname, '../blue-engine-client/src/capabilities.ts'),
  },
];
