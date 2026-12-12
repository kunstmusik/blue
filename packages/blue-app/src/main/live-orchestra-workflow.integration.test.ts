import { reconcileMixerWithArrangement } from '../shared/project-editor';
import {
  BlueData,
  BlueSynthBuilder,
  Effect,
  GenericInstrument,
  GenericScore,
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
import { join } from 'node:path';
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
import { ProjectSession } from './project-session';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { SharedProjectPlayback } from './shared-project-playback';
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
    projectDirectory: () => dir,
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
    { lifetime, source: undefined, scenario: 'BSB' },
    ...(localProject ? [{ lifetime, source: localProject, scenario: 'local' }] : []),
  ]),
)(
  'loops a Sound Object layer in place while applying a live instrument ($lifetime, $scenario)',
  async ({ lifetime, source, scenario }) => {
    const data = await traditionalProject(source);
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
      // 0.16 seconds at 44.1 kHz is exactly 441 blocks of 16 samples.
      const period = 7056;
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
