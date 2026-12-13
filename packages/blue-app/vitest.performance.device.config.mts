import { defineConfig } from 'vite-plus';
import base from './vitest.config.mts';

export default defineConfig({
  ...base,
  test: {
    ...base.test,
    include: [
      process.env.BLUE_LIVE_ORCHESTRA_DEVICE_PROFILE === '1'
        ? 'src/main/live-orchestra.performance.test.ts'
        : process.env.BLUE_LIVE_MIXER_DEVICE_PROFILE === '1'
          ? 'src/main/live-mixer.performance.test.ts'
          : 'src/main/shared-playback.performance.test.ts',
    ],
    tagsFilter: ['performance && real-engine'],
    fileParallelism: false,
    maxWorkers: 1,
    retry: 0,
  },
});
