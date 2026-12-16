import { describe, expect, it } from 'vite-plus/test';
import { codeEvaluationTarget, type SharedPlaybackStatus } from '../shared/clip-playback';
import { buildMcpEngineStatusSnapshot } from './mcp-bridge';

const shared: SharedPlaybackStatus = {
  sequence: '1',
  available: true,
  desired: 'alwaysOn',
  effective: 'alwaysOn',
  readiness: 'ready',
  transport: 'playing',
  scoreParticipating: true,
  fence: {
    documentId: 'performing',
    sessionId: 1,
    documentRevision: 2,
    generation: '3',
    runToken: '4',
    appliedRevision: '1',
  },
  tracks: [],
};

const idle = {
  isQuitting: false,
  hasBridge: true,
  hasRuntimeService: true,
  isPlaying: false,
  activeSessionAcceptingCommands: true,
  activePlaybackDocumentId: 'old-document',
  consoleTail: [],
};

describe('shared playback consumers', () => {
  it.each(['playing', 'paused', 'draining'] as const)(
    'reports the %s owner even when only Clips participate',
    (transport) => {
      for (const scoreParticipating of [true, false]) {
        const sharedPlayback = { ...shared, transport, scoreParticipating };
        expect(buildMcpEngineStatusSnapshot({ ...idle, sharedPlayback })).toMatchObject({
          connected: true,
          playbackState: transport,
          activeDocumentId: 'performing',
        });
        // The renderer mirrors a shared performance into the legacy playing flag.
        expect(codeEvaluationTarget(true, sharedPlayback)).toBe('shared');
        expect(codeEvaluationTarget(false, sharedPlayback)).toBe('shared');
        expect(codeEvaluationTarget(true, sharedPlayback)).toBe('shared');
      }
    },
  );

  it('keeps parked audio out of the transport and preserves legacy evaluation', () => {
    const parked = { ...shared, transport: 'stopped' as const, scoreParticipating: false };
    expect(buildMcpEngineStatusSnapshot({ ...idle, sharedPlayback: parked })).toMatchObject({
      connected: true,
      playbackState: 'stopped',
      activeDocumentId: null,
    });
    expect(codeEvaluationTarget(false, parked)).toBe('shared');
    expect(codeEvaluationTarget(true, parked)).toBe('shared');
    expect(codeEvaluationTarget(true, null)).toBe('realtime');
    expect(
      buildMcpEngineStatusSnapshot({ ...idle, isQuitting: true, sharedPlayback: shared }),
    ).toMatchObject({
      connected: false,
      playbackState: 'stopped',
      activeDocumentId: null,
    });
  });
});
