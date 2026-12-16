import type {
  RuntimeScoreOwner,
  RuntimeScoreSharedControl,
  RuntimeScoreSharedResult,
  RuntimeScoreSharedSnapshot,
} from '@blue/engine-client';
import { vi } from 'vite-plus/test';

export function parkedProjectAudio(
  owner: RuntimeScoreOwner,
  revision: bigint,
): RuntimeScoreSharedSnapshot {
  return {
    readiness: 'ready',
    owner,
    acceptedRevision: revision,
    appliedRevision: revision,
    lastCommandId: 0n,
    frame: 0n,
    runToken: 0n,
    beat: 0,
    pass: 0n,
    transport: 'stopped',
    scoreParticipating: false,
    sampleRate: 48000,
    ksmps: 64,
    limits: {
      candidateBytes: 8192,
      events: 64,
      pendingCommands: 16,
      retainedCommandResults: 32,
      dueEventsPerBlock: 16,
      wrapsPerBlock: 2,
      voiceRecords: 64,
      terminalRecords: 32,
      retainedGenerations: 2,
      tracks: 16,
      clips: 16,
      readerEntries: 16,
      appliedRecords: 32,
    },
    tracks: [],
    results: [],
    records: [],
    overflow: false,
  };
}

export function makeProjectAudioHost(initial: RuntimeScoreSharedSnapshot) {
  let state = initial;
  const patch = (changes: Partial<RuntimeScoreSharedSnapshot>) => {
    state = { ...state, ...changes };
  };
  const control = vi.fn(
    async (command: RuntimeScoreSharedControl): Promise<RuntimeScoreSharedResult> => {
      const previous = state.results.find((result) => result.identity === command.commandId);
      if (previous) return previous;
      if (command.kind === 'play') {
        patch({ transport: 'playing', runToken: state.runToken + 1n, scoreParticipating: true });
      } else if (command.kind === 'stop') {
        patch({ transport: 'stopped', runToken: state.runToken + 1n, scoreParticipating: false });
      }
      const result: RuntimeScoreSharedResult = {
        identity: command.commandId,
        kind: command.kind,
        code: 'applied',
        runToken: state.runToken,
        revision: state.appliedRevision,
        targetCommandId: command.commandId,
        effective: { frame: state.frame, order: 0 },
        reason: 'none',
        members: [],
      };
      patch({ lastCommandId: command.commandId, results: [result] });
      return result;
    },
  );
  return { read: vi.fn(async () => state), control, dispose: vi.fn(async () => {}), patch };
}
