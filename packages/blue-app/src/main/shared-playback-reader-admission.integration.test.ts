import { existsSync } from 'node:fs';
import { mkdtemp, open, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { RuntimeScoreSharedCandidate } from '@blue/engine-client';
import { expect, it, vi } from 'vite-plus/test';
import { createSharedPlaybackStemWav } from '../../../blue-data/src/test-support/shared-playback-project';
import { EngineBridge } from './engine-bridge';
import { EngineRuntimeService } from './engine-runtime';
import { describeSharedReaderRejection } from './runtime-score-candidate';

vi.mock('electron', () => ({ BrowserWindow: class {} }));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

const sidecar = process.env.BLUE_ENGINE_PATH;
const enabled =
  process.env.BLUE_REQUIRE_SHARED_PLAYBACK_TESTS === '1' || (sidecar && existsSync(sidecar));
const root = fileURLToPath(new URL('../../../../', import.meta.url));
const csd = `<CsoundSynthesizer>
<CsInstruments>
sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1
;@blue-score-shared-v1
;@blue-shared-prepared-readers 1
instr 1
  iClock = p2
  iDuration = p3
  p2, p3 blueSharedVoice p1, iClock, iDuration
  aL, aR blueSharedReader p5 + p6, p12
  outs aL, aR
  p2, p3 blueSharedTime iClock, iDuration
endin
</CsInstruments>
<CsScore>
f 0 z
</CsScore>
</CsoundSynthesizer>`;

it.runIf(Boolean(enabled))(
  'rejects unprepared reader publications and launches over IPC',
  async () => {
    if (!sidecar || !existsSync(sidecar))
      throw new Error('Set BLUE_ENGINE_PATH to the built sidecar.');
    const dir = await mkdtemp(join(tmpdir(), 'blue-shared-reader-admission-'));
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const service = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => sidecar,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    const bridge = new EngineBridge(
      {} as never,
      sidecar,
      undefined,
      undefined,
      'realtime',
      service,
    );
    try {
      const good = join(dir, 'good.wav');
      const unsupported = join(dir, 'unsupported.wav');
      const bytes = createSharedPlaybackStemWav(48_000);
      await writeFile(good, bytes);
      const header = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
      header.setUint32(24, 400_000, true);
      header.setUint32(28, 1_600_000, true);
      await writeFile(unsupported, bytes);

      const media = (path: string, id: bigint, clip = true) => {
        const filename = new TextEncoder().encode(path.replaceAll('\\', '/'));
        const event = {
          key: 1n,
          startBeat: 0,
          endBeat: 16,
          pfields: [1, 0, 16, filename.length, 0, 0, 16, 0, 0, 0, 0, 1, ...filename, 0, 1],
        };
        return {
          event,
          clip: {
            instanceId: id,
            trackKey: 7,
            audioReader: true,
            durationBeats: 16,
            loop: true,
            events: [event],
          },
          entry: {
            clipInstanceId: clip ? id : 0n,
            eventKey: 1n,
            mediaId: id,
            mediaRevision: 1n,
            renderedStart: 0n,
            renderedEnd: 768_000n,
            entryFrame: 0n,
          },
        };
      };
      const current = media(good, 1n);
      const startupOptions = {
        csd,
        workingDirectory: dir,
        engineOptions: ['-+rtaudio=null', '-odac', '-d', '-m0'],
      };
      const large = join(dir, 'Oversized recording.wav');
      const dataBytes = 256 * 1024 * 1024 + 4;
      const largeHeader = Buffer.from(createSharedPlaybackStemWav(48_000).subarray(0, 44));
      largeHeader.writeUInt32LE(dataBytes + 36, 4);
      largeHeader.writeUInt32LE(dataBytes, 40);
      const sparse = await open(large, 'wx');
      try {
        await sparse.writeFile(largeHeader);
        await sparse.truncate(44 + dataBytes);
      } finally {
        await sparse.close();
      }
      const oversize = media(large, 3n, false);
      await expect(
        bridge.startSharedPlayback({
          ...startupOptions,
          startup: {
            sessionId: 1n,
            isCurrent: () => true,
            prepare: (_, owner) => ({
              owner,
              revision: 1n,
              expectedAppliedRevision: 0n,
              endBeat: 32,
              tailSeconds: 0.1,
              tempo: [{ beat: 0, bpm: 60, linear: false }],
              events: [oversize.event],
              automations: [],
              trackKeys: [7],
              scoreTrackKeys: [7],
              scoreOrder: [0],
              readerEntries: [oversize.entry],
            }),
            describePublicationRejection: (candidate, result) => {
              expect(candidate.readerEntries).toEqual([oversize.entry]);
              expect(result.readerDiagnostic).toEqual({
                issue: 'capacity',
                trackKey: 7,
                clipInstanceId: 0n,
                eventKey: 1n,
              });
              return describeSharedReaderRejection(result, {
                track: 'Lead audio',
                score: 'Oversized recording.wav',
              });
            },
          },
        }),
      ).rejects.toThrow(
        /(?=.*Oversized recording\.wav)(?=.*Lead audio)(?=.*(?:limit|capacity|budget))/i,
      );

      const engine = await bridge.startSharedPlayback({
        ...startupOptions,
        startup: {
          sessionId: 1n,
          isCurrent: () => true,
          prepare: (_, owner) => ({
            owner,
            revision: 1n,
            expectedAppliedRevision: 0n,
            endBeat: 32,
            tailSeconds: 0.1,
            tempo: [{ beat: 0, bpm: 60, linear: false }],
            events: [],
            automations: [],
            clips: [current.clip],
            trackKeys: [7],
            scoreTrackKeys: [],
            scoreOrder: [],
            readerEntries: [current.entry],
          }),
        },
      });
      const ready = await vi.waitFor(async () => {
        const state = await engine.read();
        expect(state.appliedRevision).toBe(1n);
        return state;
      });
      const launch = {
        kind: 'reserve',
        grid: 'immediate',
        prepared: true,
        owner: ready.owner,
        commandId: 1n,
        requiredAppliedRevision: 1n,
        runToken: ready.runToken,
        changes: [
          { trackKey: 7, entry: 'triggerFromStart', source: { kind: 'clip', instanceId: 1n } },
        ],
      } as const;
      expect(await engine.control(launch)).toMatchObject({ code: 'reserved' });
      const playing = await vi.waitFor(async () => {
        const state = await engine.read();
        expect(state.tracks[0]?.source).toEqual({ kind: 'clip', instanceId: 1n });
        return state;
      });

      const invalid = media(unsupported, 2n, false);
      const revision: RuntimeScoreSharedCandidate = {
        owner: ready.owner,
        revision: 2n,
        expectedAppliedRevision: 1n,
        endBeat: 32,
        tailSeconds: 0.1,
        tempo: [{ beat: 0, bpm: 60, linear: false }],
        events: [invalid.event],
        automations: [],
        clips: [current.clip],
        trackKeys: [7],
        scoreTrackKeys: [7],
        scoreOrder: [0],
        readerEntries: [current.entry, invalid.entry],
      };
      expect(await engine.publish(revision)).toMatchObject({
        code: 'rejected',
        reason: 'missing-binding',
        readerDiagnostic: { issue: 'unsupported', trackKey: 7, clipInstanceId: 0n, eventKey: 1n },
      });
      expect(
        await engine.publish({
          ...revision,
          revision: 3n,
          readerEntries: [current.entry],
        }),
      ).toMatchObject({
        code: 'rejected',
        reason: 'missing-binding',
        readerDiagnostic: {
          issue: 'invalid-binding',
          trackKey: 7,
          clipInstanceId: 0n,
          eventKey: 1n,
        },
      });
      const invalidClip = media(unsupported, 2n);
      const rolling = {
        ...revision,
        revision: 4n,
        events: [],
        scoreTrackKeys: [],
        scoreOrder: [],
        clips: [current.clip, invalidClip.clip],
        readerEntries: [current.entry, invalidClip.entry],
      };
      const refusal = await engine.publish(rolling);
      expect(refusal).toMatchObject({
        code: 'rejected',
        reason: 'missing-binding',
        readerDiagnostic: { issue: 'unsupported', trackKey: 7, clipInstanceId: 2n, eventKey: 1n },
      });
      expect((await engine.publish(rolling)).readerDiagnostic).toEqual(refusal.readerDiagnostic);
      expect(
        describeSharedReaderRejection(refusal, { track: 'Lead audio', clip: 'Remote take' }),
      ).toMatch(/(?=.*Remote take)(?=.*Lead audio)(?=.*(?:format|supported))/i);

      expect(
        await engine.control({
          ...launch,
          commandId: 2n,
          runToken: playing.runToken,
          changes: [
            { trackKey: 7, entry: 'triggerFromStart', source: { kind: 'clip', instanceId: 2n } },
          ],
        }),
      ).toMatchObject({ code: 'reserved' });
      await vi.waitFor(async () => {
        const state = await engine.read();
        expect(state.results).toContainEqual(
          expect.objectContaining({ identity: 2n, code: 'rejected', reason: 'missing-binding' }),
        );
        expect(state).toMatchObject({
          readiness: 'ready',
          appliedRevision: 1n,
          runToken: playing.runToken,
          transport: 'playing',
          tracks: [{ trackKey: 7, source: { kind: 'clip', instanceId: 1n } }],
          retainedClips: [{ instanceId: 1n, mediaRevision: 1n }],
          retainedScoreReaders: [],
        });
        expect(state.records.flatMap((record) => record.releases)).toEqual([]);
      });
    } finally {
      await bridge.stopEngine(false);
      vi.unstubAllEnvs();
      await rm(dir, { force: true, recursive: true });
    }
  },
);
