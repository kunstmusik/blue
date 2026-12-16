import { LIVE_MIXER_ROUTING_FEATURE } from '@blue/engine-client/capabilities';
import { vi } from 'vite-plus/test';
import type { EngineRuntimeService } from './engine-runtime';

/** Exercise the fixed mixer protocol with a real sidecar and an older capability report. */
export function useFixedMixerPeer(runtime: EngineRuntimeService) {
  const probe = runtime.probe.bind(runtime);
  vi.spyOn(runtime, 'probe').mockImplementation(async (...args) => {
    const result = await probe(...args);
    const report = result.report;
    if (!report) return result;
    const features = report.engine.features.filter(
      (feature) => feature !== LIVE_MIXER_ROUTING_FEATURE,
    );
    return { ...result, report: { ...report, engine: { ...report.engine, features } } };
  });
}
