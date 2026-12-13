import { createInstrumentSnapshot, reconcileMixerWithArrangement } from '../shared/project-editor';
import {
  BlueData,
  BlueSynthBuilder,
  Effect,
  Element,
  GenericInstrument,
  GenericScore,
  loadInstrumentFromXML,
  type PolyObject,
  TimeBehavior,
  TimeDuration,
  TrackLayerGroup,
  UDOStyle,
} from '@blue/data';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { BlueData as ReferenceProject } from '../../../blue-data/src/blue-data';
import {
  buildSharedPlaybackReference,
  type PerformedTimelineAction,
} from '../../../blue-data/src/blue-data/shared-playback-reference';
import {
  assertExactRenderAudio,
  decodeWavFile,
} from '../../../blue-data/src/test-support/csd-render-fixtures';
import { generateRealtimePlaybackCsd } from './csd-generation';
import { existsSync } from 'node:fs';
import { mkdtemp, rm, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { it, expect, vi } from 'vite-plus/test';
import {
  makeLiveOrchestraFixture,
  orchestraTestBodies,
} from '../../../blue-data/src/blue-data/live-orchestra-fixtures';
import { EngineRuntimeService } from './engine-runtime';
import { EngineBridge } from './engine-bridge';
import type { MixerPatch } from '../shared/project-editor/contract';
import {
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
} from '../shared/project-editor/identity';
import { reconcileLiveMixerCommit } from './live-mixer-commit';
import type { LiveMixerIssue } from './live-mixer-reconciliation';
import { CurveType } from '../../../blue-data/src/time/curve-type';
import { ProjectSession } from './project-session';
import { ProjectHistory } from './project-history';
import { createDeferred, MockHistoryContext } from './project-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { SharedProjectPlayback } from './shared-project-playback';
import { readArrangementInstrumentImport } from './ipc/arrangement-instrument-import';
import { ClipStretchPreparation } from './clip-stretch-preparation';
import {
  clearSettingsCache,
  setSettingsFilePathForTesting,
  updateProjectAudioLifetime,
} from './program-settings-store';

vi.mock('electron', () => ({ app: { getPath: () => tmpdir() }, BrowserWindow: class {} }));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));
const engine = process.env.BLUE_ENGINE_PATH;
const root = fileURLToPath(new URL('../../../../', import.meta.url));

const staged = it.runIf(
  Boolean(engine && existsSync(engine)) || process.env.BLUE_REQUIRE_LIVE_ORCHESTRA_TESTS === '1',
);
async function session(data: BlueData, leadId: string, capture = false) {
  if (!engine) throw Error('Set BLUE_ENGINE_PATH to a staged sidecar.');
  const dir = await mkdtemp(join(tmpdir(), 'blue-apply-'));
  const master = join(dir, 'audio.raw');
  if (capture) vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', master);
  vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
  setSettingsFilePathForTesting(join(dir, 'settings.json'));
  clearSettingsCache();
  const runtime = new EngineRuntimeService({
    isPackaged: false,
    repoRoot: root,
    resourcesPath: root,
    getSettingsEnginePath: () => engine,
    getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
  });
  const bridge = new EngineBridge(
    {
      isDestroyed: () => false,
      webContents: { isDestroyed: () => false, send: vi.fn() },
    } as never,
    engine,
    undefined,
    undefined,
    'realtime',
    runtime,
  );
  const media = new ClipStretchPreparation({
    executeCsound: (request, hooks) => runtime.executeCsound(request, hooks),
  });
  const project = new ProjectSession();
  project.replace(data, join(dir, 'session.blue'));
  const stock = vi.fn(async (...args: Parameters<typeof generateRealtimePlaybackCsd>) =>
    generateRealtimePlaybackCsd(...args),
  );
  const restart = vi.fn();
  const notifyOrchestra = vi.fn();
  const mixerIssue = vi.fn<(issue: LiveMixerIssue) => void>();
  let diagnostics = '';
  bridge.setOutputCallback((message) => {
    diagnostics = (diagnostics + message).slice(-4096);
  });
  const shared = new SharedProjectPlayback({
    onMixerIssue: mixerIssue,
    prepareStockScore: stock,
    restartStockLoop: restart,
    notifyOrchestra,
    enabled: () => true,
    bridge: () => bridge,
    projectDirectory: () => dirname(project.read().filePath!),
    readProject: () => project.read(),
    prepareMedia: media,
    engineOptions: () => ['-+rtaudio=null', '-odac', '-d', '-m0'],
    notify: () => {},
  });
  const history = new ProjectHistory({
    session: project,
    reconciliation: new ProjectRuntimeReconciliation({
      onLiveMixerCommit: (commit) => reconcileLiveMixerCommit(bridge, () => project.read(), commit),
      onLiveOrchestraCommit: (commit) => shared.onOrchestraCommit(commit),
      getLiveOrchestraHistoryBytes: (ids) => shared.getOrchestraHistoryBytes(ids),
    }),
    publishUpdated: () => shared.onProjectEdit(),
  });
  const ctx = new MockHistoryContext('live');
  const request = () => [project.read().documentId!, project.read().revision] as const;
  const edit = async (text: string) => {
    const patch =
      data.getArrangement().getInstrumentById(leadId) instanceof BlueSynthBuilder
        ? { instrumentText: text }
        : { text };
    const result = await history.commit(
      ctx.nextCommitRequest(...request(), 'Edit Instrument', [
        { orchestra: { type: 'updateInstrument', assignmentId: leadId, patch } },
      ]),
    );
    expect(result.status).toBe('committed');
  };
  const row = () => shared.readLiveOrchestra()!.owners.find((o) => o.publicId === leadId)!;
  const apply = () => {
    const snap = shared.readLiveOrchestra()!;
    return shared.applyLiveOrchestra({
      owner: row().owner,
      expectedVersion: row().authored.version,
      documentId: snap.documentId,
      generation: snap.generation,
      correlation: 'apply-' + project.read().revision,
    });
  };
  const accepted = async () => {
    await vi.waitFor(() => expect(row().pendingCorrelation).toBeNull(), {
      interval: 5,
      timeout: 5000,
    });
    expect(row().state, row().reason?.message).toBe('current');
    expect(row().accepted).toEqual(row().authored);
  };

  const dispose = async () => {
    await shared.dispose();
    await bridge.stopEngine(false);
    await media.dispose();
    vi.unstubAllEnvs();
    clearSettingsCache();
    await rm(dir, { force: true, recursive: true });
  };
  return {
    shared,
    bridge,
    project,
    history,
    ctx,
    request,
    edit,
    row,
    apply,
    accepted,
    stock,
    restart,
    notifyOrchestra,
    mixerIssue,
    master,
    dir,
    diagnostics: () => diagnostics,
    dispose,
  };
}

staged.each([false, true])(
  'keeps applying and reversing edits in a parked stock session after rejection (mixer %s)',
  async (mixing) => {
    const { data: source, leadId } = makeLiveOrchestraFixture({ mixing });
    const data = BlueData.loadFromString(source.saveToString());
    if (mixing) reconcileMixerWithArrangement(data);
    const { shared, bridge, history, ctx, request, edit, row, apply, accepted, dispose } =
      await session(data, leadId);
    try {
      expect(updateProjectAudioLifetime('alwaysOn').ok).toBe(true);
      shared.syncProject();
      await vi.waitFor(
        () => expect(shared.status().readiness, shared.status().reason).toBe('ready'),
        { timeout: 10000 },
      );
      await accepted();
      const first = row().accepted;
      await edit('not an instrument');
      expect(apply().status).toBe('refused');
      expect(row().accepted).toEqual(first);
      if (mixing) {
        const gate = () => bridge.getChannel('gk_blue_mixgate_applied');
        const before = await gate();
        const mute = await history.commit(
          ctx.nextCommitRequest(...request(), 'Mute Master', [
            {
              score: { type: 'updateTrackLayerMuteSoloMode', mode: 'audio' },
              mixer: { type: 'updateChannel', channelId: 'master', patch: { muted: true } },
            },
          ]),
        );
        expect(mute.status).toBe('committed');
        await vi.waitFor(async () => expect(await gate()).toBeGreaterThan(before), {
          timeout: 3000,
        });
        const muted = await gate();
        await history.undo(ctx.nextUndoRequest(...request()));
        await vi.waitFor(async () => expect(await gate()).toBeGreaterThan(muted), {
          timeout: 3000,
        });
        expect(row().accepted).toEqual(first);
      }
      await history.undo(ctx.nextUndoRequest(...request()));
      await accepted();
      for (let i = 0; i < (mixing ? 2 : 100); i++) {
        await edit(orchestraTestBodies.revision.replace('0.25', String((i + 1) / 256)));
        const previous = row().accepted;
        expect(apply()).toMatchObject({ status: 'accepted' });
        await accepted();
        const applied = row().accepted;
        expect(applied).not.toEqual(previous);
        await history.undo(ctx.nextUndoRequest(...request()));
        await accepted();
        expect(row().accepted).toEqual(previous);
        await history.redo(ctx.nextRedoRequest(...request()));
        await accepted();
        expect(row().accepted).toEqual(applied);
      }
      expect(shared.status().scoreParticipating).toBe(false);
    } finally {
      await dispose();
    }
  },
  60000,
);

const body =
  'asig = vco2(p5, p4)\nasig = zdf_ladder(asig, 800, 0.5)\nasig *= linen:a(1, 0, p3, .02)\n\nblueMixerOut(asig, asig)';
const revision = body.replace(
  'asig = zdf_ladder(asig, 800, 0.5)',
  [
    'iCutoffs[] fillarray 800, 1200',
    'iN = 0',
    'while iN < 1 do',
    'iN += 1',
    'od',
    'if p4 > 0 then',
    'asig = moogladder(asig, iCutoffs[iN], .5) / 2',
    'endif',
  ].join('\n'),
);
async function traditionalProject(source?: string) {
  const data = source ? BlueData.loadFromString(await readFile(source, 'utf8')) : new BlueData();
  if (!source) {
    const properties = data.getProjectProperties();
    properties.sampleRate = properties.diskSampleRate = '44100';
    properties.ksmps = properties.diskKsmps = '16';
    properties.channels = properties.diskChannels = '2';
    properties.useZeroDbFS = properties.diskUseZeroDbFS = true;
    properties.zeroDbFS = properties.diskZeroDbFS = '1';
    const fixed = new BlueSynthBuilder();
    fixed.setInstrumentText(
      'aEnv linsegr 0, 0.004, 1, 0.05, 0\naTone oscili aEnv * p5, p4\nblueMixerOut aTone, aTone',
    );
    data.getArrangement().addInstrumentWithId(fixed, '1');
    data.getMixer().setEnabled(true);
    const echo = new Effect();
    echo.setName('Loop memory');
    echo.setStyle(UDOStyle.CLASSIC);
    echo.setCode('aEcho delay ain1, 0.08\naout1 = ain1 + aEcho * 0.5\naout2 = ain2');
    data.getMixer().getMaster().getPostEffects().push(echo);
  }
  // A local project may already contain the instrument under investigation.
  // Exercise that definition unchanged instead of installing a duplicate.
  if (
    !data
      .getArrangement()
      .getArrangement()
      .some((a) => a.arrangementId === '2')
  ) {
    const instrument = new GenericInstrument();
    instrument.setText(body);
    data.getArrangement().addInstrumentWithId(instrument, '2');
  }
  reconcileMixerWithArrangement(data);
  const notes = new GenericScore();
  notes.setTimeBehavior(TimeBehavior.NONE);
  notes.setScoreText('i2 0 0.08 330 0.1\ni1 0.12 0.04 220 0.1');
  notes.setSubjectiveDuration(TimeDuration.beats(0.16));
  (data.getScore()[0] as PolyObject)[0]!.push(notes);
  data.setRenderStartTime(0);
  data.setRenderEndTime(source ? 4 : 0.16);
  data.setLoopRendering(true);
  return data;
}

staged(
  'reports a late Csound initialization failure and corrects it on the same run',
  async () => {
    const data = await traditionalProject();
    const notes = (data.getScore()[0] as PolyObject)[0]![0] as GenericScore;
    notes.setScoreText('i2 0 0.04 330 0.1 2\ni1 0.08 0.04 220 0.1');
    data.setRenderEndTime(0.32);
    const { shared, row, edit, apply, accepted, master, dispose, diagnostics } = await session(
      data,
      '2',
      true,
    );
    try {
      expect(updateProjectAudioLifetime('renderOnPlay').ok).toBe(true);
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const before = (await shared.observe())!;
      const original = row().accepted;
      await edit('aTone vco2 p5, p4, p6\nblueMixerOut aTone, aTone');
      expect(apply()).toMatchObject({ status: 'accepted' });
      await vi.waitFor(
        () =>
          expect(row(), diagnostics()).toMatchObject({
            state: 'failed',
            reason: { code: 'preparation-failure' },
            accepted: original,
          }),
        { interval: 10, timeout: 4000 },
      );
      await edit('aTone vco2 p5, p4\nblueMixerOut aTone, aTone');
      expect(apply()).toMatchObject({ status: 'accepted' });
      await accepted();
      await vi.waitFor(
        async () => {
          const now = (await shared.observe())!;
          expect(now.runToken).toBe(before.runToken);
          expect(now.pass).toBeGreaterThan(before.pass + 2n);
        },
        { timeout: 3000 },
      );
      expect(row().accepted).not.toEqual(original);
      await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true);
      const captured = JSON.parse(await readFile(master + '.actions.json', 'utf8'));
      expect(captured.complete).toBe(false);
    } finally {
      await dispose();
    }
  },
  15000,
);

staged.each([false, true])(
  'reverses a claimed Apply when Save As moves directory %s',
  async (move) => {
    const data = await traditionalProject();
    const { shared, project, dir, bridge, edit, row, apply, dispose, diagnostics } = await session(
      data,
      '2',
    );
    const resume = createDeferred<void>();
    try {
      expect(updateProjectAudioLifetime('renderOnPlay').ok).toBe(true);
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const before = (await shared.observe())!;
      const initial = row().accepted;
      const client = bridge.getClient()!;
      const send = client.sendOrchestraRevision.bind(client);
      const acceptedRevisions: bigint[] = [];
      vi.spyOn(client, 'sendOrchestraRevision').mockImplementation(async (request, canSend) => {
        const result = await send(request, canSend);
        if (result.ok && result.receipt.outcome === 'applied') {
          acceptedRevisions.push(result.receipt.appliedRevision);
          if (acceptedRevisions.length === 1) await resume.promise;
        }
        return result;
      });
      await edit('aTone oscili p5, p4 * 2\nblueMixerOut aTone, aTone');
      expect(apply().status).toBe('accepted');
      await vi.waitFor(() => expect(acceptedRevisions).toEqual([1n]), {
        interval: 5,
        timeout: 4000,
      });
      project.publishPath(join(dir, move ? 'other' : '.', 'new.blue'));
      shared.onProjectSavedAs();
      resume.resolve();
      await vi.waitFor(() => expect(acceptedRevisions, diagnostics()).toEqual([1n, 2n]), {
        interval: 5,
        timeout: 4000,
      });
      expect((await shared.observe())!.runToken).toBe(before.runToken);
      expect(row().state).toBe(move ? 'reopen-audio' : 'edited');
      if (!move) expect(row().accepted).toEqual(initial);
    } finally {
      resume.resolve();
      await dispose();
    }
  },
  15000,
);

// The fixture uses binary fractions for both the note levels and every
// revision's gain. Keep the sustained lead entirely on the other channel so
// the right-channel sum can be checked exactly without a tolerance.
function verifyPercussion(
  pcm: Buffer,
  origin: number,
  end: number,
  clips: boolean,
  changes: readonly { frame: string; body: string; publicId: number }[],
) {
  const quantum = 64;
  const period = (clips ? 64 : 240) * quantum;
  // [onset block, duration in blocks, amplitude] in the authored score.
  const attacks = clips
    ? ([
        [0, 5, 0.625],
        [17, 7, -0.125],
      ] as const)
    : ([
        [0, 8, 0.125],
        [127, 5, -0.25],
        [128, 4, 0.375],
        [160, 11, 0.125],
      ] as const);
  const expected = new Float64Array(end);
  let next = 0;
  let level = 0.125;
  const versions = changes.map(({ frame, body, publicId }, i) => {
    const gain = i % 2 === 1 ? 0.125 : -(i / 2 + 1) / 512;
    expect(publicId).toBe(1);
    expect(body).toBe(orchestraTestBodies.drums.replace('0.125', String(gain)));
    return { frame: Number(frame), gain };
  });
  for (let cycle = origin; cycle < end; cycle += period) {
    for (const [start, blocks, amplitude] of attacks) {
      const at = cycle + start * quantum;
      if (at >= end) break;
      while (next < versions.length && versions[next]!.frame <= at) level = versions[next++]!.gain;
      for (let f = at; f < Math.min(end, at + blocks * quantum); f++)
        expected[f]! += amplitude * level;
    }
  }
  const compare = (samples: Float64Array) => {
    for (let f = 0; f < end; f++) {
      const actual = pcm.readDoubleLE(16 + f * 16 + 8);
      if (actual !== samples[f])
        throw new Error(
          'Drum mismatch at frame ' + f + ' expected ' + samples[f] + ' received ' + actual,
        );
    }
  };
  compare(expected);
  const attack = expected.findIndex((v) => v !== 0);
  expect(attack).toBeGreaterThanOrEqual(0);
  expected.fill(0, attack, attack + quantum);
  expect(() => compare(expected)).toThrow('Drum mismatch at frame ' + attack + ' ');
}

const liveEditProfiles = (['Score', 'Clips', 'mixed'] as const).flatMap((profile) =>
  (['alwaysOn', 'renderOnPlay'] as const).flatMap((lifetime) =>
    [true, false].flatMap((mixing) =>
      [44100, 48000].map((rate) => ({ profile, lifetime, mixing, rate })),
    ),
  ),
);

staged.each(liveEditProfiles)(
  'reverses 100 sounding $profile edits at $rate ($lifetime, mixer $mixing)',
  async ({ profile, lifetime, mixing, rate }) => {
    const {
      data: source,
      drumId,
      sceneId,
      drumTrack,
      lead,
    } = makeLiveOrchestraFixture({ mixing, statefulMixer: false });
    lead.setText(orchestraTestBodies.lead.replace('aLead * 0.5', 'aLead * 0'));
    const props = source.getProjectProperties();
    props.sampleRate = props.diskSampleRate = String(rate);
    // Preserve the exact block boundaries in the fixture at either rate.
    source
      .getScore()
      .getTimeContext()
      .getTempoMap()
      .setTempoPoint(0, 0, rate / 400, CurveType.CONSTANT);
    source.setLoopRendering(true);
    source.setRenderEndTime(0.64);
    source.getClips().launchQuantization = 'None';
    if (profile === 'mixed') {
      const cells = source.getClips().getScene(sceneId)!.cells;
      cells.splice(
        cells.findIndex((c) => c.trackId === drumTrack.getUniqueId()),
        1,
      );
    }
    const data = BlueData.loadFromString(source.saveToString());
    if (mixing) reconcileMixerWithArrangement(data);
    const {
      shared,
      history,
      ctx,
      request,
      edit,
      row,
      apply,
      accepted,
      dispose,
      diagnostics,
      master,
    } = await session(data, drumId, true);
    try {
      expect(updateProjectAudioLifetime(lifetime).ok).toBe(true);
      shared.syncProject();
      if (lifetime === 'alwaysOn')
        await vi.waitFor(() => expect(shared.status().readiness, diagnostics()).toBe('ready'), {
          timeout: 10000,
        });
      if (profile !== 'Clips') expect(await shared.play(), diagnostics()).toBe(true);
      if (profile !== 'Score') {
        expect(
          await shared.command({ ...shared.status().fence!, type: 'launch', sceneId }, true),
        ).toEqual({ ok: true });
        await vi.waitFor(() =>
          expect(shared.status().tracks.some((t) => t.source === 'clip')).toBe(true),
        );
      }
      const first = (await shared.observe())!;
      const original = row().accepted;
      for (let i = 0; i < 100; i++) {
        // Edit the percussive part. The sustained lead keeps sounding across edits.
        await edit(orchestraTestBodies.drums.replace('0.125', String(-(i + 1) / 512)));
        expect(apply(), diagnostics()).toMatchObject({ status: 'accepted' });
        await accepted();
        expect(row().accepted).not.toEqual(original);
        await history.undo(ctx.nextUndoRequest(...request()));
        await accepted();
        expect(row().accepted).toEqual(original);
      }
      const last = (await shared.observe())!;
      expect(last.runToken).toBe(first.runToken);
      expect(last.frame).toBeGreaterThan(first.frame);
      expect(shared.status().scoreParticipating).toBe(profile !== 'Clips');
      expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true)).toEqual({
        ok: true,
      });
      const actions = JSON.parse(await readFile(master + '.actions.json', 'utf8'));
      expect(actions.overflow).toBe(false);
      expect(actions.orchestra).toHaveLength(200);
      const pcm = await readFile(master);
      expect(pcm.readUInt32LE(8)).toBe(rate);
      const origin = last.records.find(
        ({ result }) =>
          result.code === 'applied' && result.kind === (profile === 'Clips' ? 'reserve' : 'play'),
      )?.result.effective?.frame;
      expect(origin).toBeDefined();
      verifyPercussion(
        pcm,
        Number(origin!),
        Number(last.frame),
        profile === 'Clips',
        actions.orchestra,
      );
    } finally {
      await dispose();
    }
  },
  120000,
);

staged.each([true, false])(
  'sounds a newly added assignment, withdraws it and restores it on Undo (mixing %s)',
  async (mixing) => {
    const fixture = makeLiveOrchestraFixture({ mixing, includeLead: false });
    const data = BlueData.loadFromString(fixture.data.saveToString());
    reconcileMixerWithArrangement(data);
    data.setRenderEndTime(0.64);
    data.setLoopRendering(true);
    const notes = new GenericScore();
    notes.setScoreText('i2 0 0.08 220 0.1');
    notes.setTimeBehavior(TimeBehavior.NONE);
    notes.setSubjectiveDuration(TimeDuration.beats(0.16));
    data.getClips().launchQuantization = 'None';
    const trackId = fixture.leadTrack.getUniqueId();
    data.getClips().setCell(fixture.sceneId, {
      kind: 'clip',
      mode: 'loop',
      trackId,
      groupId: fixture.group.getUniqueId(),
      id: fixture.leadClipId,
      item: notes,
    });
    const {
      project,
      shared,
      history,
      ctx,
      request,
      edit,
      row,
      apply,
      accepted,
      master,
      dispose,
      diagnostics,
    } = await session(data, '2', true);
    try {
      expect(updateProjectAudioLifetime('renderOnPlay').ok).toBe(true);
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const start = (await shared.observe())!;
      const add = await history.commit(
        ctx.nextCommitRequest(...request(), 'Add Instrument', [
          { orchestra: { type: 'addInstrument', instrumentType: 'generic' } },
        ]),
      );
      expect(add.status).toBe('committed');
      expect(row(), JSON.stringify(shared.readLiveOrchestra())).toMatchObject({
        state: 'inactive',
        accepted: null,
      });
      await edit('aVoice = 0.25\nblueMixerOut aVoice, -aVoice');
      expect(row().state, row().reason?.message).toBe('edited');
      const submitted = apply();
      expect(submitted.status, JSON.stringify(submitted)).toBe('accepted');
      await accepted();
      const added = await history.commit(
        ctx.nextCommitRequest(...request(), 'Add notes', [
          {
            score: {
              type: 'addTrackItem',
              track: {
                rootGroupId: fixture.group.getUniqueId(),
                trackId,
                projectSessionId: project.read().sessionId,
                projectRevision: project.read().revision,
              },
              item: { objectType: 'GenericScore', serializedXml: notes.saveAsXML().toXml() },
              startBeats: 0,
            },
          },
        ]),
      );
      expect(added.status).toBe('committed');
      const waitPasses = async () => {
        const first = (await shared.observe())!;
        await vi.waitFor(
          async () => {
            const now = (await shared.observe())!;
            expect(now.runToken).toBe(start.runToken);
            expect(now.pass).toBeGreaterThan(first.pass + 1n);
          },
          { timeout: 3000, interval: 10 },
        );
        return (await shared.observe())!.frame;
      };
      const scoreEnd = await waitPasses();
      expect(
        await shared.command(
          { ...shared.status().fence!, type: 'launch', sceneId: fixture.sceneId },
          true,
        ),
      ).toEqual({ ok: true });
      await vi.waitFor(() =>
        expect(shared.status().tracks.find((t) => t.trackId === trackId)?.source).toBe('clip'),
      );
      const clipsEnd = await waitPasses();
      await history.commit(
        ctx.nextCommitRequest(...request(), 'Disable Instrument', [
          { orchestra: { type: 'updateAssignment', assignmentId: '2', enabled: false } },
        ]),
      );
      await vi.waitFor(() => expect(row().accepted).toBeNull());
      await waitPasses();
      const offStart = (await shared.observe())!.frame;
      const offEnd = await waitPasses();
      await history.undo(ctx.nextUndoRequest(...request()));
      await accepted();
      const restored = await waitPasses();
      await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true);
      const raw = await readFile(master);
      const audible = (from: bigint, to: bigint) => {
        for (let frame = Number(from); frame < Number(to); frame++) {
          if (raw.readDoubleLE(16 + frame * 16 + 8) < -0.15) return true;
        }
        return false;
      };
      expect(audible(start.frame, scoreEnd)).toBe(true);
      expect(audible(scoreEnd, clipsEnd)).toBe(true);
      expect(audible(offStart, offEnd)).toBe(false);
      expect(audible(offEnd, restored)).toBe(true);
    } finally {
      await dispose();
    }
  },
  15000,
);

const localProject = process.env.BLUE_TEST_ORCHESTRA_PROJECT;
staged('publishes new assignment identities before opening audio', async () => {
  const data = await traditionalProject();
  const { history, ctx, request, row, notifyOrchestra, dispose } = await session(data, '3');
  try {
    const added = await history.commit(
      ctx.nextCommitRequest(...request(), 'Add Instrument', [
        { orchestra: { type: 'addInstrument', instrumentType: 'generic' } },
      ]),
    );
    expect(added.status).toBe('committed');
    const entry = row();
    expect(entry.state).toBe('audio-off');
    const withNewOwner = expect.objectContaining({ owners: expect.arrayContaining([entry]) });
    expect(notifyOrchestra).toHaveBeenLastCalledWith(withNewOwner);
    await history.undo(ctx.nextUndoRequest(...request()));
    expect(row()).toBeUndefined();
    expect(notifyOrchestra.mock.lastCall?.[0].owners).toHaveLength(2);
    expect(notifyOrchestra).not.toHaveBeenLastCalledWith(withNewOwner);
    await history.redo(ctx.nextRedoRequest(...request()));
    expect(row()).toEqual(entry);
    expect(notifyOrchestra).toHaveBeenLastCalledWith(withNewOwner);
  } finally {
    await dispose();
  }
});

staged(
  'explains the rejected instrument when its fixed companion also needs the shared clock',
  async () => {
    const data = await traditionalProject();
    data.setLoopRendering(false);
    const [fixed, generic] = data.getArrangement().getArrangement();
    (fixed!.instr as BlueSynthBuilder).setInstrumentText(
      'kAge = timek:k()\naTone oscili p5, p4\nblueMixerOut aTone, aTone',
    );
    (generic!.instr as GenericInstrument).setText(
      body.replace('linen:a(1, 0, p3, .02)', 'active:k(1)'),
    );
    const { shared, stock, row, dispose } = await session(data, '2');
    try {
      expect(updateProjectAudioLifetime('alwaysOn').ok).toBe(true);
      shared.syncProject();
      await vi.waitFor(
        () => expect(shared.status().readiness, shared.status().reason).toBe('ready'),
        { timeout: 5000 },
      );
      expect(stock).toHaveBeenCalledTimes(1);
      expect(row().reason?.message).toMatch(/standard Csound playback.*Instrument 2.*active/);
    } finally {
      await dispose();
    }
  },
  10000,
);

staged.each(['BSB', 'Generic'] as const)(
  'keeps a non-replaceable Generic on the shared loop with a fixed timed %s',
  async (kind) => {
    const data = await traditionalProject();
    const [fixed, generic] = data.getArrangement().getArrangement();
    const timed = 'kAge = timek:k()\naTone oscili p5, p4\nblueMixerOut aTone, aTone';
    if (kind === 'BSB') {
      (fixed!.instr as BlueSynthBuilder).setInstrumentText(timed);
    } else {
      const voice = new GenericInstrument();
      voice.setText(timed);
      fixed!.instr = voice;
    }
    (generic!.instr as GenericInstrument).setText('Slabel = "fixed"\n' + body);
    const { shared, stock, restart, row, apply, dispose } = await session(data, '2');
    try {
      expect(updateProjectAudioLifetime('renderOnPlay').ok).toBe(true);
      expect(await shared.play(), shared.status().reason).toBe(true);
      const first = (await shared.observe())!;
      expect(row().reason?.message).toMatch(/Instrument 2.*strings/);
      expect(row().accepted).toEqual(row().authored);
      expect(row().accepted?.label).toBe('startup');
      expect(apply().status).toBe('refused');
      await vi.waitFor(
        async () => {
          const next = (await shared.observe())!;
          expect(next.pass).toBeGreaterThan(first.pass + 1n);
          expect(next).toMatchObject({
            owner: first.owner,
            runToken: first.runToken,
            transport: 'playing',
          });
        },
        { timeout: 3000 },
      );
      expect(stock).not.toHaveBeenCalled();
      expect(restart).not.toHaveBeenCalled();
    } finally {
      await dispose();
    }
  },
  10000,
);

staged('undoes and redoes applied BSB code on the same rolling transport', async () => {
  const data = await traditionalProject();
  const { shared, history, ctx, request, edit, row, apply, accepted, restart, stock, dispose } =
    await session(data, '1');
  try {
    expect(updateProjectAudioLifetime('renderOnPlay').ok).toBe(true);
    shared.syncProject();
    expect(await shared.play()).toBe(true);
    await accepted();
    const first = (await shared.observe())!;
    const previous = row().accepted;
    await edit(revision);
    expect(row().state).toBe('edited');
    expect(apply().status, row().reason?.message).toBe('accepted');
    await accepted();
    const applied = row().accepted;
    expect(applied).not.toEqual(previous);
    await history.undo(ctx.nextUndoRequest(...request()));
    await accepted();
    expect(row().accepted).toEqual(previous);
    await history.redo(ctx.nextRedoRequest(...request()));
    await accepted();
    expect(row().accepted).toEqual(applied);
    expect(await shared.observe()).toMatchObject({
      runToken: first.runToken,
      transport: 'playing',
    });
    expect(stock).not.toHaveBeenCalled();
    expect(restart).not.toHaveBeenCalled();
  } finally {
    await dispose();
  }
});

const lifetimes = ['alwaysOn', 'renderOnPlay'] as const;
staged.each(lifetimes)(
  'returns to the accepted Score with a pending Send (%s)',
  async (lifetime) => {
    const fixture = makeLiveOrchestraFixture({ mixing: true, statefulMixer: false });
    const data = BlueData.loadFromString(fixture.data.saveToString());
    reconcileMixerWithArrangement(data);
    data.setRenderEndTime(8);
    data.getClips().launchQuantization = '1/2';
    const {
      shared,
      ctx,
      history,
      request,
      edit,
      apply,
      accepted,
      dispose,
      diagnostics,
      mixerIssue,
    } = await session(data, fixture.leadId);
    try {
      expect(updateProjectAudioLifetime(lifetime).ok).toBe(true);
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const first = (await shared.observe())!;
      for (const mixer of [
        { type: 'addSubChannel', name: 'New bus' },
        { type: 'addSend', channelId: fixture.leadId, chain: 'post', sendChannel: 'New bus' },
      ] as const) {
        expect(
          (await history.commit(ctx.nextCommitRequest(...request(), 'Edit Mixer', [{ mixer }])))
            .status,
        ).toBe('committed');
      }
      await vi.waitFor(() =>
        expect(mixerIssue.mock.lastCall?.[0].detail).toMatch(/routing is pending/),
      );
      const trackId = fixture.leadTrack.getUniqueId();
      const source = () => shared.status().tracks.find((t) => t.trackId === trackId)?.source;
      // This checks routing through a pending Send. Reserve early in a two-beat
      // interval so host load cannot turn it into a last-block preparation race.
      await vi.waitFor(async () => expect((await shared.observe())!.beat % 2).toBeLessThan(1), {
        timeout: 2000,
      });
      expect(
        await shared.command(
          { ...shared.status().fence!, type: 'launch', sceneId: fixture.sceneId },
          true,
        ),
      ).toEqual({ ok: true });
      await vi.waitFor(() => expect(source()).toBe('clip'), { timeout: 3000 });
      await edit(orchestraTestBodies.revision);
      expect(apply().status).toBe('accepted');
      await accepted();
      expect(
        await shared.command({ ...shared.status().fence!, type: 'return-track', trackId }, true),
      ).toEqual({ ok: true });
      await vi.waitFor(() => expect(source()).toBe('score'), { timeout: 3000 });
      const last = (await shared.observe())!;
      expect(last.runToken).toBe(first.runToken);
      expect(
        last.records.some(
          ({ result }) =>
            result.kind === 'reserve' &&
            result.code === 'applied' &&
            result.members.some((m) => m.source.kind === 'score'),
        ),
      ).toBe(true);
      expect(mixerIssue.mock.lastCall?.[0].detail).toMatch(/routing is pending/);
    } finally {
      await dispose();
    }
  },
  15000,
);
staged.each(lifetimes)(
  'keeps Apply and looping independent of pending subchannel and Send edits (%s)',
  async (lifetime) => {
    const data = await traditionalProject();
    const {
      project,
      shared,
      history,
      ctx,
      request,
      mixerIssue,
      edit,
      row,
      apply,
      accepted,
      restart,
      stock,
      dispose,
    } = await session(data, '2');
    const mixer = () => project.read().data!.getMixer();
    const commit = async (patch: MixerPatch) => {
      const result = await history.commit(
        ctx.nextCommitRequest(...request(), 'Edit mixer', [{ mixer: patch }]),
      );
      expect(result.status).toBe('committed');
    };
    try {
      expect(updateProjectAudioLifetime(lifetime).ok).toBe(true);
      shared.syncProject();
      expect(await shared.play()).toBe(true);
      await accepted();
      const first = (await shared.observe())!;
      // A late control write from another project cannot advance this Score.
      shared.onOrchestraCommit({
        documentId: 'different-project',
        revision: project.read().revision + 1,
        patches: [{ mixer: { type: 'updateChannel', channelId: '1', patch: { level: -3 } } }],
      });
      expect(apply().status).toBe('unchanged');
      await accepted();
      await commit({ type: 'addSubChannel', name: 'Room' });
      await vi.waitFor(() =>
        expect(mixerIssue.mock.lastCall?.[0].detail).toMatch(/routing is pending/),
      );
      await history.undo(ctx.nextUndoRequest(...request()));
      await vi.waitFor(() => expect(mixerIssue.mock.lastCall?.[0].detail).toBeNull());
      await history.redo(ctx.nextRedoRequest(...request()));
      await vi.waitFor(() =>
        expect(mixerIssue.mock.lastCall?.[0].detail).toMatch(/routing is pending/),
      );
      const channelId = getMixerChannelSnapshotId(mixer().getSubChannels()[0]!);
      const effect = new Effect();
      effect.setName('ReverbSC');
      effect.setStyle(UDOStyle.CLASSIC);
      effect.setCode('aout1, aout2 reverbsc ain1, ain2, 0.8, 9000');
      await commit({
        type: 'addEffectFromLibrary',
        channelId,
        chain: 'pre',
        libraryEffectId: '__new__',
        effectXml: effect.saveAsXML().toXml(),
      });
      for (const source of ['1', '2']) {
        await commit({ type: 'addSend', channelId: source, chain: 'post', sendChannel: 'Room' });
      }
      const sendId = getMixerEntrySnapshotId(mixer().getChannels()[1]!.getPostEffects()[0]!);
      await commit({
        type: 'updateSend',
        channelId: '2',
        chain: 'post',
        entryId: sendId,
        patch: { level: 0.3 },
      });
      await vi.waitFor(async () =>
        expect((await shared.observe())!.pass).toBeGreaterThan(first.pass),
      );
      expect(mixerIssue.mock.lastCall?.[0].detail).toMatch(/routing is pending/);
      const beforeNotes = (await shared.observe())!.appliedRevision;
      const groupEdit = await history.commit(
        ctx.nextCommitRequest(...request(), 'Add Track group', [
          { score: { type: 'addLayerGroup', groupType: 'track' } },
        ]),
      );
      expect(groupEdit.status).toBe('committed');
      const afterGroup = await vi.waitFor(
        async () => {
          const observed = (await shared.observe())!;
          expect(observed.appliedRevision).toBeGreaterThan(beforeNotes);
          return observed;
        },
        { timeout: 3000 },
      );
      const group = project
        .read()
        .data!.getScore()
        .find((g): g is TrackLayerGroup => g instanceof TrackLayerGroup)!;
      const notes = new GenericScore();
      notes.setScoreText('i2 0 0.04 220 0.1');
      notes.setTimeBehavior(TimeBehavior.NONE);
      notes.setSubjectiveDuration(TimeDuration.beats(0.04));
      const added = await history.commit(
        ctx.nextCommitRequest(...request(), 'Add notes to Track', [
          {
            score: {
              type: 'addTrackItem',
              track: {
                rootGroupId: group.getUniqueId(),
                trackId: group[0]!.getUniqueId(),
                projectSessionId: project.read().sessionId,
                projectRevision: project.read().revision,
              },
              item: { objectType: 'GenericScore', serializedXml: notes.saveAsXML().toXml() },
              startBeats: 0,
            },
          },
        ]),
      );
      expect(added.status).toBe('committed');
      await vi.waitFor(
        async () =>
          expect((await shared.observe())!.appliedRevision).toBeGreaterThan(
            afterGroup.appliedRevision,
          ),
        { timeout: 3000 },
      );
      await edit(revision);
      expect(row().state, row().reason?.message).toBe('edited');
      expect(apply().status).toBe('accepted');
      await accepted();
      expect(await shared.observe()).toMatchObject({
        owner: first.owner,
        runToken: first.runToken,
        transport: 'playing',
      });
      expect(restart).not.toHaveBeenCalled();
      expect(stock).not.toHaveBeenCalled();
      expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true)).toEqual({
        ok: true,
      });
      expect(await shared.play()).toBe(true);
      await accepted();
      expect(mixerIssue.mock.lastCall?.[0].detail).toBeNull();
      expect(mixer().getSubChannels()[0]!.getPreEffects()).toHaveLength(1);
      expect(mixer().getChannels()[1]!.getPostEffects()).toHaveLength(1);
      await commit({
        type: 'updateSend',
        channelId: '2',
        chain: 'post',
        entryId: sendId,
        patch: { enabled: false },
      });
      await vi.waitFor(() =>
        expect(mixerIssue.mock.lastCall?.[0]).toMatchObject({
          restartRequired: true,
          detail: expect.stringMatching(/Send routing is pending/),
        }),
      );
      await history.undo(ctx.nextUndoRequest(...request()));
      await vi.waitFor(() => expect(mixerIssue.mock.lastCall?.[0].detail).toBeNull());
      await accepted();
    } finally {
      await dispose();
    }
  },
);
staged.each(
  lifetimes.flatMap((lifetime) => [
    { lifetime, source: undefined, scenario: 'Generic' },
    { lifetime, source: undefined, scenario: 'four seconds' },
    { lifetime, source: undefined, scenario: 'BSB' },
    ...(localProject ? [{ lifetime, source: localProject, scenario: 'local' }] : []),
  ]),
)(
  'loops a Sound Object layer in place while applying a live instrument ($lifetime, $scenario)',
  async ({ lifetime, source, scenario }) => {
    const data = await traditionalProject(source);
    if (scenario === 'four seconds') {
      const phrase = (data.getScore()[0] as PolyObject)[0]![0]! as GenericScore;
      phrase.setScoreText(
        Array.from(
          { length: 25 },
          (_, index) =>
            'i2 ' +
            (index * 0.16).toFixed(2) +
            ' 0.08 330 0.1\ni1 ' +
            (index * 0.16 + 0.12).toFixed(2) +
            ' 0.04 220 0.1',
        ).join('\n'),
      );
      phrase.setSubjectiveDuration(TimeDuration.beats(4));
      data.setRenderEndTime(4);
    }
    if (scenario === 'BSB') {
      const bsb = new BlueSynthBuilder();
      bsb.setInstrumentText(body);
      data.getArrangement().getArrangement()[1]!.instr = bsb;
    }
    const original = data.saveToString();
    const {
      shared,
      row,
      edit,
      apply,
      accepted,
      stock,
      restart,
      dir,
      master,
      diagnostics,
      dispose,
    } = await session(data, '2', true);
    try {
      expect(updateProjectAudioLifetime(lifetime).ok).toBe(true);
      shared.syncProject();
      const playing = await shared.play();
      expect(playing, shared.status().reason ?? diagnostics()).toBe(true);
      expect(stock, row().reason?.message).not.toHaveBeenCalled();
      await accepted();
      const first = (await shared.observe())!;
      expect(first.ksmps).toBe(16);
      expect(first.tracks).toEqual([]);
      const origin = first.records.find(
        ({ result }) => result.kind === 'play' && result.code === 'applied',
      )!.result.effective!.frame;
      const waitPass = (pass: bigint) =>
        vi.waitFor(
          async () => {
            const snapshot = await shared.observe();
            expect(snapshot?.pass, diagnostics()).toBeGreaterThanOrEqual(pass);
            expect(snapshot).toMatchObject({
              owner: first.owner,
              runToken: first.runToken,
              transport: 'playing',
            });
          },
          { timeout: 12000, interval: 15 },
        );
      await waitPass(first.pass + 1n);
      await edit(revision);
      expect(row().state).toBe('edited');
      expect(apply().status, row().reason?.message).toBe('accepted');
      await accepted();
      await waitPass((await shared.observe())!.pass + 2n);
      expect(restart).not.toHaveBeenCalled();
      expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true)).toEqual({
        ok: true,
      });
      await vi.waitFor(() => expect(existsSync(master + '.actions.json')).toBe(true), {
        timeout: 3000,
      });
      const raw = await readFile(master);
      const samples = Float64Array.from({ length: (raw.length - 16) / 8 }, (_, i) =>
        raw.readDoubleLE(16 + i * 8),
      );
      expect(samples.some((s) => Math.abs(s) > 0.001)).toBe(true);
      if (source) return;
      const capture = JSON.parse(await readFile(master + '.actions.json', 'utf8'));
      expect(capture.orchestra).toHaveLength(1);
      const changed = capture.orchestra[0];
      const frame = Number(BigInt(changed.frame) - origin);
      // Both phrases end on a 16-sample boundary at 44.1 kHz.
      const period = scenario === 'four seconds' ? 176400 : 7056;
      const endFrame = (Math.floor(frame / period) + 2) * period;
      const actions: PerformedTimelineAction[] = [{ ...changed, frame }];
      for (let at = period; at < endFrame; at += period) {
        actions.push({ kind: 'wrap', frame: at, beat: 0, order: 0 });
      }
      const reference = buildSharedPlaybackReference(
        ReferenceProject.loadFromString(original),
        {
          initialBeat: 0,
          scoreParticipating: true,
          endFrame,
          actions: actions.sort((a, b) => a.frame - b.frame || a.order - b.order),
        },
        undefined,
        Number(origin),
      );
      await writeFile(join(dir, 'reference.csd'), reference.csdText);
      await promisify(execFile)(
        'csound',
        ['-d', '-m0', '--format=wav:double', '-o', 'reference.wav', 'reference.csd'],
        { cwd: dir },
      );
      const expected = decodeWavFile(join(dir, 'reference.wav'));
      // Compare full passes of a still-rolling transport. The bounded disk
      // performance also emits a final end-of-score block, absent at a wrap.
      const length = (Number(origin) + endFrame) * 2;
      expect(expected.samples.length).toBeGreaterThanOrEqual(length);
      assertExactRenderAudio(
        { ...expected, samples: expected.samples.slice(0, length) },
        {
          sampleRate: raw.readUInt32LE(8),
          channels: raw.readUInt32LE(12),
          samples: samples.slice(0, (Number(origin) + endFrame) * 2),
        },
      );
    } finally {
      await dispose();
    }
  },
  35000,
);

staged(
  'keeps unsupported Sound Object projects on standard playback and explains why',
  async () => {
    const data = await traditionalProject();
    data.setLoopRendering(false);
    data.getGlobalOrcSco().setGlobalSco('i2 0 0.04 220 0.1');
    const { shared, stock, row, apply, dispose } = await session(data, '2');
    try {
      expect(updateProjectAudioLifetime('alwaysOn').ok).toBe(true);
      shared.syncProject();
      await vi.waitFor(
        () => expect(shared.status().readiness, shared.status().reason).toBe('ready'),
        { timeout: 5000 },
      );
      expect(stock).toHaveBeenCalledTimes(1);
      expect(row().state).toBe('reopen-audio');
      expect(row().reason?.message).toMatch(/standard Csound playback.*global tempo/);
      expect(apply().status).toBe('refused');
    } finally {
      await dispose();
    }
  },
  10000,
);

staged(
  'hears a new Track using an existing Orchestra source on the next pass',
  async () => {
    const data = await traditionalProject();
    const layer = (data.getScore()[0] as PolyObject)[0]!;
    const notes = layer.pop() as GenericScore;
    const { project, history, request, ctx, shared, row, master, dispose } = await session(
      data,
      '2',
      true,
    );
    try {
      expect(updateProjectAudioLifetime('renderOnPlay').ok).toBe(true);
      expect(await shared.play(), shared.status().reason).toBe(true);
      const first = (await shared.observe())!;
      const untilApplied = async (after: bigint) =>
        vi.waitFor(
          async () => {
            const snapshot = (await shared.observe())!;
            expect(
              snapshot.appliedRevision,
              row().reason?.message ?? shared.status().reason,
            ).toBeGreaterThan(after);
            expect(snapshot).toMatchObject({
              owner: first.owner,
              runToken: first.runToken,
              transport: 'playing',
            });
            return snapshot;
          },
          { timeout: 3000, interval: 10 },
        );
      const groupEdit = await history.commit(
        ctx.nextCommitRequest(...request(), 'Add Track group', [
          { score: { type: 'addLayerGroup', groupType: 'track' } },
        ]),
      );
      expect(groupEdit.status).toBe('committed');
      const added = await untilApplied(first.appliedRevision);
      const group = project
        .read()
        .data!.getScore()
        .find((g): g is TrackLayerGroup => g instanceof TrackLayerGroup)!;
      expect(added.tracks).toHaveLength(group.length);
      const track = {
        rootGroupId: group.getUniqueId(),
        trackId: group[0]!.getUniqueId(),
        projectSessionId: project.read().sessionId,
        projectRevision: project.read().revision,
      };
      const noteEdit = await history.commit(
        ctx.nextCommitRequest(...request(), 'Add notes to Track', [
          {
            score: {
              type: 'addTrackItem',
              track,
              item: { objectType: 'GenericScore', serializedXml: notes.saveAsXML().toXml() },
              startBeats: 0,
            },
          },
        ]),
      );
      expect(noteEdit.status).toBe('committed');
      const placed = await untilApplied(added.appliedRevision);
      await vi.waitFor(async () =>
        expect((await shared.observe())!.pass).toBeGreaterThan(placed.pass + 1n),
      );
      await history.undo(ctx.nextUndoRequest(...request()));
      const undone = await untilApplied(placed.appliedRevision);
      await history.redo(ctx.nextRedoRequest(...request()));
      const redone = await untilApplied(undone.appliedRevision);
      await vi.waitFor(async () =>
        expect((await shared.observe())!.pass).toBeGreaterThan(redone.pass + 1n),
      );
      expect(row().state).toBe('current');
      expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true)).toEqual({
        ok: true,
      });
      await vi.waitFor(() => expect(existsSync(master + '.actions.json')).toBe(true));
      const raw = await readFile(master);
      const samples = Float64Array.from({ length: (raw.length - 16) / 8 }, (_, i) =>
        raw.readDoubleLE(16 + i * 8),
      );
      expect(samples.subarray(0, Number(added.frame) * 2).every((s) => s === 0)).toBe(true);
      expect(
        samples
          .subarray(Number(placed.frame) * 2, Number(undone.frame) * 2)
          .some((s) => Math.abs(s) > 0.01),
      ).toBe(true);
      expect(samples.subarray(Number(redone.frame) * 2).some((s) => Math.abs(s) > 0.01)).toBe(true);
    } finally {
      await dispose();
    }
  },
  20000,
);

staged.each([
  { scenario: 'modulated insert', source: undefined },
  ...(localProject ? [{ scenario: 'local', source: localProject }] : []),
])(
  'starts a fixed helper on the first playback block and matches the ordinary Disk CSD ($scenario)',
  async ({ source }) => {
    const data = source
      ? BlueData.loadFromString(await readFile(source, 'utf8'))
      : await traditionalProject();
    if (!source) {
      const bsb = data.getArrangement().getArrangement()[0]!.instr as BlueSynthBuilder;
      bsb.setAlwaysOnInstrumentText(
        'aLeft, aRight blueMixerIn\naPhase phasor 2\nkClock = timek:k() / 1000\nblueMixerOut aLeft * aPhase, aRight * kClock',
      );
      data.setRenderEndTime(0);
    }
    const disk = data.toDiskCSD();
    data.setLoopRendering(true);
    const { shared, stock, dir, master, dispose, diagnostics } = await session(data, '1', true);
    try {
      expect(updateProjectAudioLifetime('renderOnPlay').ok).toBe(true);
      expect(await shared.play(), shared.status().reason ?? diagnostics()).toBe(true);
      expect(stock).not.toHaveBeenCalled();
      const first = (await shared.observe())!;
      const origin = Number(
        first.records.find(({ result }) => result.kind === 'play' && result.code === 'applied')!
          .result.effective!.frame,
      );
      await vi.waitFor(
        async () => expect((await shared.observe())!.pass).toBeGreaterThan(first.pass),
        { timeout: 8000 },
      );
      expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true)).toEqual({
        ok: true,
      });
      await vi.waitFor(() => expect(existsSync(master + '.actions.json')).toBe(true));
      const raw = await readFile(master);
      await writeFile(join(dir, 'ordinary.csd'), disk);
      await promisify(execFile)(
        'csound',
        ['-d', '-m0', '--format=wav:double', '-o', 'ordinary.wav', 'ordinary.csd'],
        { cwd: dir },
      );
      const expected = decodeWavFile(join(dir, 'ordinary.wav'));
      const channels = raw.readUInt32LE(12);
      const length = (source ? 4 * first.sampleRate : 7056) * channels;
      expect(origin).toBeGreaterThan(0);
      expect(expected.samples.subarray(0, length).some((s) => Math.abs(s) > 0.001)).toBe(true);
      const samples = Float64Array.from({ length }, (_, i) =>
        raw.readDoubleLE(16 + (origin * channels + i) * 8),
      );
      assertExactRenderAudio(
        { ...expected, samples: expected.samples.slice(0, length) },
        { sampleRate: first.sampleRate, channels, samples },
      );
    } finally {
      await dispose();
    }
  },
  16000,
);

staged(
  'imports a Unicode instrument and edits its independent copy through audible Undo and Redo',
  async () => {
    const fixture = makeLiveOrchestraFixture({ mixing: false, includeLead: false });
    const data = BlueData.loadFromString(fixture.data.saveToString());
    const signal = (amp: number) => `aVoice = ${amp}\nblueMixerOut aVoice * p4, aVoice * (1 - p4)`;
    const original = signal(0.125);
    const edited = signal(0.375);
    (data.getArrangement().getInstrumentById('1') as GenericInstrument).setText(signal(0));
    reconcileMixerWithArrangement(data);
    data.setRenderEndTime(0.64);
    data.setLoopRendering(true);
    const {
      shared,
      history,
      ctx,
      request,
      project,
      edit,
      row,
      apply,
      accepted,
      master,
      dir,
      dispose,
      diagnostics,
    } = await session(data, '3', true);
    try {
      expect(updateProjectAudioLifetime('renderOnPlay').ok).toBe(true);
      shared.syncProject();
      expect(await shared.play(), diagnostics()).toBe(true);
      const start = (await shared.observe())!;
      const source = new GenericInstrument();
      source.setName('海のベース');
      source.setText(original);
      const path = join(dir, '海のベース.binstr');
      await writeFile(path, source.saveAsXML().toXml(), 'utf8');
      const xml = await readArrangementInstrumentImport({ canceled: false, filePaths: [path] });
      const loaded = loadInstrumentFromXML(Element.parse(xml!));
      expect(loaded?.getName()).toBe(source.getName());
      expect(
        (
          await history.commit(
            ctx.nextCommitRequest(...request(), 'Import Instrument', [
              {
                orchestra: {
                  type: 'pasteInstrument',
                  instrument: createInstrumentSnapshot('imported', loaded!),
                },
              },
            ]),
          )
        ).status,
      ).toBe('committed');
      const imported = () => shared.readLiveOrchestra()!.owners.find((o) => o.publicId === '2')!;
      await vi.waitFor(() => expect(imported().state, imported().reason?.message).toBe('current'));
      const originalVersion = imported().accepted;
      expect(
        (
          await history.commit(
            ctx.nextCommitRequest(...request(), 'Duplicate Instrument', [
              { orchestra: { type: 'duplicateAssignment', sourceAssignmentId: '2' } },
            ]),
          )
        ).status,
      ).toBe('committed');
      await accepted();
      expect(row().owner.key).not.toBe(imported().owner.key);
      const instrument = (id: string) =>
        project.read().data!.getArrangement().getInstrumentById(id) as GenericInstrument;
      expect(instrument('2')).not.toBe(instrument('3'));

      const notes = new GenericScore();
      notes.setTimeBehavior(TimeBehavior.NONE);
      notes.setSubjectiveDuration(TimeDuration.beats(0.16));
      notes.setScoreText('i2 0 0.05 1\ni3 0 0.05 0');
      expect(
        (
          await history.commit(
            ctx.nextCommitRequest(...request(), 'Add notes', [
              {
                score: {
                  type: 'addTrackItem',
                  track: {
                    rootGroupId: fixture.group.getUniqueId(),
                    trackId: fixture.leadTrack.getUniqueId(),
                    projectSessionId: project.read().sessionId,
                    projectRevision: project.read().revision,
                  },
                  item: { objectType: 'GenericScore', serializedXml: notes.saveAsXML().toXml() },
                  startBeats: 0,
                },
              },
            ]),
          )
        ).status,
      ).toBe('committed');
      const observeWindow = async () => {
        const afterPass = (pass: bigint) =>
          vi.waitFor(
            async () => {
              const next = (await shared.observe())!;
              expect(next).toMatchObject({ runToken: start.runToken, transport: 'playing' });
              expect(next.pass).toBeGreaterThan(pass);
              return next;
            },
            { interval: 10, timeout: 3000 },
          );
        // A definition change leaves notes already sounding on their previous version.
        const first = await afterPass((await shared.observe())!.pass);
        const last = await afterPass(first.pass);
        expect(imported().accepted).toEqual(originalVersion);
        expect(instrument('2').getText()).toBe(original);
        return [first.frame, last.frame] as const;
      };
      const baseline = await observeWindow();
      await edit(edited);
      expect(apply().status).toBe('accepted');
      await accepted();
      const changed = await observeWindow();
      await history.undo(ctx.nextUndoRequest(...request()));
      await accepted();
      expect(instrument('3').getText()).toBe(original);
      const undone = await observeWindow();
      await history.redo(ctx.nextRedoRequest(...request()));
      await accepted();
      expect(instrument('3').getText()).toBe(edited);
      const redone = await observeWindow();
      await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true);
      await vi.waitFor(() => expect(existsSync(master + '.actions.json')).toBe(true));
      const raw = await readFile(master);
      expect(raw.readUInt32LE(12)).toBe(2);
      const count = ([from, to]: readonly [bigint, bigint], right: number) => {
        let matches = 0;
        for (let frame = Number(from); frame < Number(to); frame++) {
          if (
            raw.readDoubleLE(16 + frame * 16) === 0.125 &&
            raw.readDoubleLE(24 + frame * 16) === right
          )
            matches++;
        }
        return matches;
      };
      for (const [window, expected, other] of [
        [baseline, 0.125, 0.375],
        [changed, 0.375, 0.125],
        [undone, 0.125, 0.375],
        [redone, 0.375, 0.125],
      ] as const) {
        expect(count(window, expected)).toBeGreaterThan(64);
        expect(count(window, other)).toBe(0);
      }
    } finally {
      await dispose();
    }
  },
  16000,
);
