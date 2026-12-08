import { defineConfig } from 'vite-plus';
import base from './vitest.config.mts';

export default defineConfig({
  ...base,
  test: {
    ...base.test,
    include: ['src/main/shared-playback.performance.test.ts'],
    tagsFilter: ['performance && real-engine'],
    fileParallelism: false,
    maxWorkers: 1,
    retry: 0,
  },
});
