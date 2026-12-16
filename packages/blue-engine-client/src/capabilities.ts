/**
 * Protocol version 2: automation create/update payloads carry the
 * authoritative Java-canonical decimal resolution text (see protocol.ts).
 * The app, engine client, and bundled engine change atomically; version 2 is
 * an incompatible schema marker so an accidentally mixed pairing fails the
 * handshake before any automation command is published.
 */
export const BLUE_ENGINE_PROTOCOL_VERSION = 2;
export const BLUE_ENGINE_CAPABILITIES_SCHEMA_VERSION = 1;
export const CSOUND_IO_FEATURE = 'csound-io-v1';
export const CSOUND_UTILITY_FEATURE = 'csound-utility-v1';
export const CSOUND_PERFORMANCE_FEATURE = 'csound-performance-v1';
export const CSOUND_CONFINED_RENDER_FEATURE = 'csound-confined-render-v5';
/** Declared by engines whose automation payload uses exact decimal text. */
export const AUTOMATION_DECIMAL_FEATURE = 'automation-decimal-v1';
/** Declared by engines supporting the native owner lifetime monitor. */
export const OWNER_LIVENESS_FEATURE = 'owner-liveness-v1';
/** Declared by engines supporting bounded batch channel set/get commands. */
export const BATCH_CHANNELS_FEATURE = 'batch-channels-v1';
export const ORDERED_GATE_WRITE_FEATURE = 'batch-gate-writes-v1';
/** Declared by engines supporting bounded batch automation create/update commands. */
export const BATCH_AUTOMATIONS_FEATURE = 'batch-automations-v1';
/** Declared by engines supporting realtime mixer revision publication. */
export const LIVE_MIXER_REVISION_FEATURE = 'live-mixer-v2';
export const LIVE_ORCHESTRA_FEATURE = 'live-orchestra-v1';
/** Declared by engines accepting atomic Orchestra owner installation and withdrawal. */
export const LIVE_ORCHESTRA_STRUCTURAL_FEATURE = 'live-orchestra-structural-v1';
/** Declared by engines accepting reusable processor instrument definitions. */
export const LIVE_MIXER_INSTRUMENT_FEATURE = 'live-mixer-instr-v1';
/** Declared by engines accepting opt-in failed cold owner information. */
export const LIVE_MIXER_FAILURE_FEATURE = 'live-mixer-failure-v1';
export const LIVE_MIXER_CAPACITY_FEATURE = 'live-mixer-capacity-v1';
/** Declared by engines supporting realtime mixer audio metering publication. */
export const MIXER_METERING_FEATURE = 'mixer-metering-v1';
/** Declares the sidecar protocol. The selected session has a separate readiness check. */
export const RUNTIME_SCORE_CHANNEL_ORDER_FEATURE = 'runtime-score-channel-order-v1';
export const RUNTIME_SCORE_SHARED_FEATURE = 'runtime-score-shared-v1';
/** Declares support for parking and playing an intact Csound Score in the shared host. */
export const RUNTIME_SCORE_SHARED_STOCK_FEATURE = 'runtime-score-shared-stock-v1';
export const RUNTIME_SCORE_SHARED_CLIP_PHASE_FEATURE = 'runtime-score-shared-clip-phase-v1';
/** Declares support for atomically removing the running Score's bounded end during Seek. */
export const RUNTIME_SCORE_SHARED_CLEAR_END_FEATURE = 'runtime-score-shared-clear-end-v1';
export const PROJECT_INPUT_FEATURE = 'project-input-v1';
export const PROJECT_EVALUATE_FEATURE = 'project-evaluate-v1';
export const RUNTIME_SCORE_FEATURE = 'runtime-score-v6';
export const RUNTIME_SCORE_CLIPS_FEATURE = 'runtime-score-clips-v5';
export const RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE = 'runtime-score-clips-feedback-v1';
export const RUNTIME_SCORE_WIDE_PFIELDS_FEATURE = 'runtime-score-wide-pfields-v1';

export interface EngineCapabilities {
  schemaVersion: 1;
  engineVersion: string;
  protocolVersion: number;
  sourceRevision: string;
  features: string[];
}

export function hasEngineFeature(capabilities: EngineCapabilities, feature: string): boolean {
  return capabilities.features.includes(feature);
}

export class EngineCapabilitiesDecodeError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'EngineCapabilitiesDecodeError';
  }
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

export function decodeEngineCapabilities(value: unknown): EngineCapabilities {
  if (!isObject(value)) {
    throw new EngineCapabilitiesDecodeError('Engine capabilities must be an object');
  }
  if (value.schemaVersion !== BLUE_ENGINE_CAPABILITIES_SCHEMA_VERSION) {
    throw new EngineCapabilitiesDecodeError('Unsupported engine capabilities schema');
  }
  if (typeof value.engineVersion !== 'string' || value.engineVersion.trim() === '') {
    throw new EngineCapabilitiesDecodeError('Engine version is required');
  }
  if (!Number.isInteger(value.protocolVersion) || Number(value.protocolVersion) <= 0) {
    throw new EngineCapabilitiesDecodeError('Protocol version must be a positive integer');
  }
  if (typeof value.sourceRevision !== 'string' || value.sourceRevision.trim() === '') {
    throw new EngineCapabilitiesDecodeError('Source revision is required');
  }
  if (
    !Array.isArray(value.features) ||
    value.features.some((feature) => typeof feature !== 'string')
  ) {
    throw new EngineCapabilitiesDecodeError('Engine features must be strings');
  }
  return {
    schemaVersion: 1,
    engineVersion: value.engineVersion,
    protocolVersion: Number(value.protocolVersion),
    sourceRevision: value.sourceRevision,
    features: [...value.features],
  };
}

export function decodeEngineCapabilitiesJson(json: string): EngineCapabilities {
  try {
    return decodeEngineCapabilities(JSON.parse(json));
  } catch (error) {
    if (error instanceof EngineCapabilitiesDecodeError) {
      throw error;
    }
    throw new EngineCapabilitiesDecodeError('Engine capabilities are not valid JSON');
  }
}
export const LIVE_MIXER_ROUTING_FEATURE = 'live-mixer-routing-v1';
export const LIVE_MIXER_ROUTE_AUTOMATION_FEATURE = 'live-mixer-route-automation-v1';
export const SHARED_AUDITION_FEATURE = 'runtime-score-shared-audition-v1';
export const SHARED_MACHINE_AUTOMATION_FEATURE = 'runtime-score-shared-machine-automation-v1';
export const SHARED_PRIVATE_MACHINES_FEATURE = 'runtime-score-shared-private-machines-v1';
