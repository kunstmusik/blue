import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { BlueData } from '@blue/data';
import { afterEach, expect, it, vi } from 'vite-plus/test';
import type { ProjectDocumentPatch } from '../shared/project-editor';
import {
  makeLiveOrchestraFixture,
  orchestraTestBodies,
  orchestraTestTiming,
} from '../../../blue-data/src/blue-data/live-orchestra-fixtures';
import {
  buildSharedPlaybackReference,
  type PerformedTimelineAction,
} from '../../../blue-data/src/blue-data/shared-playback-reference';
import { BlueSynthBuilder } from '../../../blue-data/src/instruments/blue-synth-builder';
import { BSBKnob } from '../../../blue-data/src/instruments/blue-synth-builder/bsb-knob';
import { OpcodeDefinition } from '../../../blue-data/src/opcodes/opcode-definition';
import { CurveType } from '../../../blue-data/src/time/curve-type';
import { TimePosition } from '../../../blue-data/src/time/time-position';
import { TrackLayerGroup } from '../../../blue-data/src/score/track/track-layer-group';
import {
  assertExactRenderAudio,
  decodeWavFile,
} from '../../../blue-data/src/test-support/csd-render-fixtures';
import { ClipStretchPreparation } from './clip-stretch-preparation';
import { EngineBridge } from './engine-bridge';
import { EngineRuntimeService } from './engine-runtime';
import {
  clearSettingsCache,
  setSettingsFilePathForTesting,
  updateProjectAudioLifetime,
} from './program-settings-store';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { ProjectSession } from './project-session';
import { SharedProjectPlayback } from './shared-project-playback';

vi.mock('electron', () => ({ BrowserWindow: class {} }));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

const root = fileURLToPath(new URL('../../../../', import.meta.url));
const sidecar = process.env.BLUE_ENGINE_PATH;
const enabled =
  process.env.BLUE_REQUIRE_LIVE_ORCHESTRA_TESTS === '1' ||
  (process.env.BLUE_TEST_LIVE_ORCHESTRA === '1' && sidecar && existsSync(sidecar));
const run = promisify(execFile);
const { sampleRate } = orchestraTestTiming;
const framesPerBeat = sampleRate / 2;

type CapturedOrchestraAction = Omit<
  Extract<PerformedTimelineAction, { kind: 'orchestra' }>,
  'frame'
> & {
  readonly frame: string;
};

afterEach(() => {
  vi.unstubAllEnvs();
  clearSettingsCache();
});

const scenarios = (
  [
    { profile: 'Score', mixing: false, sparse: false },
    { profile: 'Score', mixing: true, sparse: true },
    { profile: 'Clips', mixing: false, sparse: false },
    { profile: 'Clips', mixing: true, sparse: true },
    { profile: 'Score and Clips', mixing: false, sparse: false },
    { profile: 'Score and Clips', mixing: true, sparse: false },
    { profile: 'Retire and undo', mixing: true, sparse: false },
    { profile: 'Retire and undo', mixing: false, sparse: false },
    { profile: 'Track override', mixing: true, sparse: false },
    { profile: 'Track override', mixing: false, sparse: false },
    { profile: 'Clips with Generic startup dependencies', mixing: false, sparse: false },
    { profile: 'Score with BSB startup dependencies', mixing: true, sparse: false },
  ] as const
).flatMap((scenario) =>
  ['renderOnPlay', 'alwaysOn'].map((lifetime) => ({
    ...scenario,
    lifetime: lifetime as 'renderOnPlay' | 'alwaysOn',
  })),
);

// A looping Clip keeps producing attacks at high rates while the edit compiles.
// Compare the recorded change against one disk CSD in both engine lifetimes.
const parityCases = scenarios.flatMap((scenario) => {
  const rates =
    scenario.profile === 'Clips with Generic startup dependencies' ||
    scenario.profile === 'Score with BSB startup dependencies'
      ? [48000]
      : scenario.profile === 'Clips' && scenario.mixing
        ? [32000, 44100, 48000, 88200, 96000, 192000]
        : [44100, 48000];
  const layouts: { rate: number; channels: number; quantum: number }[] = rates.map((rate) => ({
    rate,
    channels: 2,
    quantum: orchestraTestTiming.quantum,
  }));
  if (scenario.profile === 'Clips') {
    // Exercise direct outc and the mixer with a partial startup route and a
    // replacement that addresses every lane. Onsets straddle control blocks.
    layouts.push(
      { rate: 48000, channels: 1, quantum: 96 },
      { rate: 48000, channels: 4, quantum: 75 },
      // Keep the complete performance within the fixed capture sample budget.
      { rate: 12000, channels: 128, quantum: 24 },
    );
  }
  if (scenario.profile === 'Score and Clips' && !scenario.mixing) {
    layouts.push({ rate: 48000, channels: 8, quantum: 96 });
  }
  return layouts.map((layout) => ({ ...scenario, ...layout }));
});

function makeGainOpcode(name: string, body: string): OpcodeDefinition {
  const opcode = new OpcodeDefinition();
  opcode.setName(name);
  opcode.setOutTypes('i');
  opcode.setInTypes('i');
  opcode.setCode('iValue xin\n' + body);
  return opcode;
}

function addStartupDependencies(
  { data, lead, leadId }: ReturnType<typeof makeLiveOrchestraFixture>,
  widgets: boolean,
): string {
  data.getGlobalOrcSco().setGlobalOrc('giProjectGain init 0.5');
  data.getTableSet().setTables('f 101 0 8 -2 0.25 0.75');
  data
    .getOpcodeList()
    .addOpcode(makeGainOpcode('FixtureProjectGain', 'xout iValue * giProjectGain'));
  data
    .getOpcodeList()
    .addOpcode(makeGainOpcode('FixtureNested', 'xout FixtureProjectGain(iValue) + 0.125'));

  const template = (index: number, oscillator: string, output: string) =>
    [
      `iSample table ${index}, 101`,
      'iGain = FixtureVoiceGain(iSample) + giProjectGain * giInstrumentGain',
      'aEnv linsegr 0, 0.008, 1, 0.2, 0',
      oscillator,
      output,
    ].join('\n');
  const start = template(
    0,
    'aLead oscili p5 * aEnv * iGain' +
      (widgets ? ' * <voiceGain>, p4 + <voiceOffset> * 64' : ', p4'),
    'blueMixerOut aLead, aLead * 0.5',
  );
  const revised = template(
    1,
    'aLead oscili p5 * aEnv * iGain' +
      (widgets ? ' * <voiceOffset>, p4 * 2 + <voiceGain> * 64' : ', p4 * 2'),
    'blueMixerOut aLead * -0.5, aLead',
  );

  const instrument = widgets ? new BlueSynthBuilder() : lead;
  instrument.setGlobalOrc('giInstrumentGain init 0.125');
  instrument
    .getOpcodeList()
    .addOpcode(makeGainOpcode('FixtureVoiceGain', 'xout FixtureNested(iValue) * giInstrumentGain'));
  if (instrument instanceof BlueSynthBuilder) {
    instrument.setName(lead.getName());
    for (const [name, value] of [
      ['voiceGain', 0.75],
      ['voiceOffset', 0.25],
    ] as const) {
      const knob = new BSBKnob();
      knob.objectName = name;
      knob.setValue(value);
      instrument.getGraphicInterface().getRootGroup().addChild(knob);
    }
    instrument.setInstrumentText(start);
    data
      .getArrangement()
      .getArrangement()
      .find(({ arrangementId }) => arrangementId === leadId)!.instr = instrument;
  } else {
    instrument.setText(start);
  }
  return revised;
}

it.runIf(Boolean(enabled)).each(parityCases)(
  'nulls a performed $profile body edit at $rate ($channels channels, ksmps $quantum, $lifetime, mixer $mixing, sparse $sparse)',
  async ({ profile, mixing, sparse, lifetime, rate, channels, quantum }) => {
    expect(
      sidecar && existsSync(sidecar),
      'Set BLUE_ENGINE_PATH to the staged Orchestra sidecar.',
    ).toBeTruthy();
    const evidenceRoot = process.env.BLUE_SHARED_TEST_CAPTURE_ROOT;
    if (evidenceRoot) await mkdir(evidenceRoot, { recursive: true });
    const directory = await mkdtemp(join(evidenceRoot ?? tmpdir(), 'blue-live-orchestra-'));
    const masterPath = join(directory, 'master.raw');
    vi.stubEnv('BLUE_TEST_LIVE_ORCHESTRA', '1');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', masterPath);
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    expect(updateProjectAudioLifetime(lifetime).ok).toBe(true);

    const runtime = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => sidecar!,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    const bridge = new EngineBridge(
      {} as never,
      sidecar,
      undefined,
      undefined,
      'realtime',
      runtime,
    );
    let diagnostics = '';
    bridge.setOutputCallback((message) => {
      diagnostics = (diagnostics + message).slice(-8192);
    });
    const media = new ClipStretchPreparation({
      executeCsound: (request, hooks) => runtime.executeCsound(request, hooks),
    });
    const fixture = makeLiveOrchestraFixture({ mixing, sparse, statefulMixer: channels === 2 });
    const { data, sceneId, leadId, drumId, drumTrack, group, drumClipId } = fixture;
    const properties = data.getProjectProperties();
    properties.sampleRate = properties.diskSampleRate = String(rate);
    properties.channels = properties.diskChannels = String(channels);
    properties.ksmps = properties.diskKsmps = String(quantum);
    const bsb = profile === 'Score with BSB startup dependencies';
    const genericDependencies = profile === 'Clips with Generic startup dependencies';
    const startupDependencies = bsb || genericDependencies;
    let revision: string = orchestraTestBodies.revision;
    if (startupDependencies) revision = addStartupDependencies(fixture, bsb);
    if (channels !== 2) {
      // Exercise actual Csound header reads in the live and standalone bodies.
      revision = 'iScale = (sr / kr + ksmps + nchnls_i + 0dbfs + A4) / 512\n' + revision;
      const lanes = Array.from(
        { length: channels },
        (_, index) => `aLead * iScale * ${index + 1} / nchnls`,
      );
      if (mixing) {
        revision = revision.replace(/blueMixerOut .+$/, 'blueMixerOut ' + lanes.join(', '));
      } else {
        // A stored panner preference must have no effect on an unmixed
        // multichannel session or on the corresponding single disk render.
        data.getMixer().setPanningEnabled(true);
        fixture.lead.setText(orchestraTestBodies.lead.replace(/blueMixerOut .+$/, 'outc aLead'));
        const pairs = lanes.map((expression, index) => `${index + 1}, ${expression}`);
        const statements = 'outch ' + pairs.join(channels > 64 ? ', ' : '\noutch ');
        revision = revision.replace(/blueMixerOut .+$/, statements);
      }
    }
    data
      .getScore()
      .getTimeContext()
      .getTempoMap()
      .setTempoPoint(0, 0, (60 * rate) / framesPerBeat, CurveType.CONSTANT);
    const drumTrackId = drumTrack.getUniqueId();
    const leadTrackId = fixture.leadTrack.getUniqueId();
    const retirement = profile === 'Retire and undo';
    const trackEdit = profile === 'Track override';
    const trackBody = 'aHit = -p4\nblueMixerOut aHit, aHit * 0.5';
    const mixed = profile === 'Score and Clips' || trackEdit;
    const clipsOnly = profile === 'Clips' || genericDependencies;
    const scene = data.getClips().getScene(sceneId)!;
    if (mixed)
      scene.cells.splice(
        scene.cells.findIndex(({ trackId }) => trackId === leadTrackId),
        1,
      );
    if (clipsOnly) data.getMixer().setExtraRenderTime(0);
    data.getClips().launchQuantization = 'None';
    const endFrame = 1200 * quantum;
    if (!clipsOnly) data.setRenderEndTime(endFrame / framesPerBeat);
    const session = new ProjectSession();
    const xml = data.saveToString();
    session.replace(BlueData.loadFromString(xml), join(directory, 'project.blue'));
    const shared = new SharedProjectPlayback({
      requireLiveMixer: true,
      enabled: () => true,
      readProject: () => session.read(),
      bridge: () => bridge,
      projectDirectory: () => directory,
      engineOptions: () => ['-+rtaudio=null', '-odac', '-m0', '-d'],
      prepareMedia: media,
      notify: () => {},
    });
    const history = new ProjectHistory({
      session,
      publishUpdated: () => {},
      reconciliation: new ProjectRuntimeReconciliation({
        onRuntimeScoreCommit: () => {
          shared.onProjectEdit();
        },
        onLiveOrchestraCommit: (commit) => shared.onOrchestraCommit(commit),
      }),
    });
    const context = new MockHistoryContext('orchestra-parity');
    const commit = async (label: string, patch: ProjectDocumentPatch) => {
      const { documentId, revision } = session.read();
      expect(
        (await history.commit(context.nextCommitRequest(documentId!, revision, label, [patch])))
          .status,
      ).toBe('committed');
    };
    const edit = (text: string) =>
      commit('Edit Instrument', {
        orchestra: {
          type: 'updateInstrument',
          assignmentId: leadId,
          patch: bsb ? { instrumentText: text } : { text },
        },
      });
    const status = () => shared.readLiveOrchestra();
    const lead = () => status()?.owners.find(({ publicId }) => publicId === leadId);
    const submit = (correlation: string) =>
      shared.applyLiveOrchestra({
        documentId: status()!.documentId,
        generation: status()!.generation,
        owner: lead()!.owner,
        expectedVersion: lead()!.authored.version,
        correlation,
      });
    const format = (raw: Buffer) => ({
      sampleRate: raw.readUInt32LE(8),
      channels: raw.readUInt32LE(12),
      samples: Float64Array.from({ length: (raw.length - 16) / 8 }, (_, index) =>
        raw.readDoubleLE(16 + index * 8),
      ),
    });
    const observed = async () => (await shared.observe())!;
    const applied = async () =>
      (await observed()).records
        .map(({ result }) => result)
        .filter(({ code }) => code === 'applied');

    try {
      expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
      expect(bridge.supportsLiveOrchestra()).toBe(true);
      shared.syncProject();
      if (lifetime === 'alwaysOn') {
        // Compiling the wide mixer can exceed the default one-second wait on a busy host.
        await vi.waitFor(() => expect(shared.status().readiness, diagnostics).toBe('ready'), {
          interval: 5,
          timeout: 8000,
        });
        await vi.waitFor(
          async () => expect((await observed()).frame).toBeGreaterThan(16n * BigInt(quantum)),
          { interval: 5 },
        );
      }
      if (clipsOnly) {
        expect(
          await shared.command({ ...shared.status().fence!, type: 'launch', sceneId }, true),
        ).toEqual({ ok: true });
      } else {
        expect(await shared.play(), `${shared.status().reason ?? ''}\n${diagnostics}`).toBe(true);
      }
      expect(lead(), JSON.stringify(status())).toMatchObject({
        state: 'current',
        accepted: expect.anything(),
      });
      const requested = await vi.waitFor(
        async () => {
          const result = (await applied()).find(
            ({ kind }) => kind === (clipsOnly ? 'reserve' : 'play'),
          );
          expect(result?.effective).toBeDefined();
          return result!;
        },
        { interval: 5 },
      );
      const origin = requested.effective!.frame;
      const original = lead()!.accepted;
      const invalid = 'aLead = unfinished\nblueMixerOut aLead, aLead';
      await edit(invalid);
      expect(lead()).toMatchObject({ state: 'edited', accepted: original });
      const savedDraft = session.read().data!.saveToString();
      await writeFile(join(directory, 'project.blue'), savedDraft);
      history.checkpointSave();
      expect(history.isDirty()).toBe(false);
      // This is a local DSP error, so the compiler decides. Rejecting a
      // definition must leave the accepted attacks and transport intact.
      expect(submit('invalid-body')).toMatchObject({ status: 'accepted' });
      await vi.waitFor(
        () =>
          expect(lead(), diagnostics).toMatchObject({
            state: 'failed',
            reason: { code: 'compile-failure' },
            accepted: original,
          }),
        { interval: 5, timeout: 3000 },
      );

      let acceptedScoreRevision: bigint | undefined;
      let revised = data;
      if (mixed) {
        const revisionBefore = BigInt(shared.status().fence!.appliedRevision);
        const track = {
          rootGroupId: group.getUniqueId(),
          trackId: drumTrackId,
          projectSessionId: session.read().sessionId,
          projectRevision: session.read().revision,
        };
        await commit('Move Score drums one block', {
          score: {
            type: 'moveTrackItems',
            moves: [
              {
                source: { track, objectIndex: 0 },
                destination: track,
                targetStartBeats: quantum / framesPerBeat,
              },
            ],
          },
        });
        await vi.waitFor(
          () =>
            expect(BigInt(shared.status().fence!.appliedRevision)).toBeGreaterThan(revisionBefore),
          { interval: 5 },
        );
        acceptedScoreRevision = BigInt(shared.status().fence!.appliedRevision);
        revised = data.deepCopy('history');
        const revisedGroup = revised
          .getScore()
          .find((candidate) => candidate instanceof TrackLayerGroup)!;
        revisedGroup[0]![0]!.setStartTime(TimePosition.beats(quantum / framesPerBeat));
        expect(
          await shared.command({ ...shared.status().fence!, type: 'launch', sceneId }, true),
        ).toEqual({ ok: true });
        await vi.waitFor(
          () =>
            expect(
              shared.status().tracks.find(({ trackId }) => trackId === drumTrackId)?.source,
            ).toBe('clip'),
          { interval: 5 },
        );
        expect(lead()!.accepted).toEqual(original);
      }

      await edit(revision);
      expect(submit('valid-body')).toMatchObject({ status: 'accepted' });
      await vi.waitFor(
        () =>
          expect(lead(), JSON.stringify(status()) + diagnostics).toMatchObject({
            state: 'current',
          }),
        { interval: 5, timeout: 3000 },
      );
      expect(lead()!.accepted).not.toEqual(original);
      const records = await applied();
      const actions: PerformedTimelineAction[] = [];
      const relative = (frame: bigint) => Number(frame - origin);
      if (mixed) {
        const publication = records.find(
          ({ kind, revision }) => kind === 'publish' && revision === acceptedScoreRevision,
        )!;
        const launch = records.find(({ kind }) => kind === 'reserve')!;
        expect(publication.effective).toBeDefined();
        expect(launch.effective).toBeDefined();
        actions.push(
          {
            kind: 'revision',
            frame: relative(publication.effective!.frame),
            order: publication.effective!.order,
            revision: acceptedScoreRevision!,
          },
          {
            kind: 'source',
            frame: relative(launch.effective!.frame),
            order: launch.effective!.order,
            changes: [
              { trackId: drumTrackId, source: { kind: 'clip', sceneId, clipId: drumClipId } },
            ],
          },
        );
      }
      if (retirement) {
        const waitUntil = async (block: number) =>
          vi.waitFor(
            async () =>
              expect((await observed()).frame).toBeGreaterThan(origin + BigInt(block * quantum)),
            { interval: 5, timeout: 3000 },
          );
        await waitUntil(145);
        await commit('Remove Instrument', {
          orchestra: { type: 'removeAssignment', assignmentId: leadId },
        });
        expect(lead()).toBeUndefined();
        await waitUntil(410);
        await history.undo(
          context.nextUndoRequest(session.read().documentId!, session.read().revision),
        );
        await vi.waitFor(() => expect(lead(), diagnostics).toMatchObject({ state: 'current' }), {
          interval: 5,
          timeout: 3000,
        });
      }
      if (trackEdit) {
        const ref = () => ({
          rootGroupId: group.getUniqueId(),
          trackId: drumTrackId,
          projectSessionId: session.read().sessionId,
          projectRevision: session.read().revision,
        });
        await commit('Create Track Instrument', {
          score: { type: 'createTrackInstrument', track: ref(), instrumentType: 'generic' },
        });
        await commit('Edit Track Instrument', {
          score: { type: 'updateTrackInstrument', track: ref(), patch: { text: trackBody } },
        });
        const trackRow = () =>
          status()!.owners.find((candidate) => candidate.owner.kind === 'track');
        const row = trackRow()!;
        expect(row, JSON.stringify(status())).toMatchObject({ state: 'edited', accepted: null });
        expect(
          shared.applyLiveOrchestra({
            documentId: status()!.documentId,
            generation: status()!.generation,
            owner: row.owner,
            expectedVersion: row.authored.version,
            correlation: 'install-track',
          }),
        ).toMatchObject({ status: 'accepted' });
        await vi.waitFor(
          () => expect(trackRow(), diagnostics).toMatchObject({ state: 'current' }),
          { interval: 5, timeout: 3000 },
        );
        // More than a whole Clip cycle must use the embedded source.
        const through = (await observed()).frame + 128n * BigInt(quantum);
        await vi.waitFor(async () => expect((await observed()).frame).toBeGreaterThan(through), {
          interval: 5,
        });
        await commit('Clear Track Instrument', {
          score: { type: 'clearTrackInstrument', track: ref() },
        });
        const cleared = (await observed()).frame + 128n * BigInt(quantum);
        await vi.waitFor(async () => expect((await observed()).frame).toBeGreaterThan(cleared), {
          interval: 5,
        });
        expect(
          await shared.command(
            { ...shared.status().fence!, type: 'return-now', trackId: drumTrackId },
            true,
          ),
        ).toEqual({ ok: true });
        const back = await vi.waitFor(
          async () => {
            const record = (await applied()).find(
              (result) =>
                result.kind === 'reserve' && result.members.some((m) => m.source.kind === 'score'),
            );
            expect(record?.effective).toBeDefined();
            return record!.effective!;
          },
          { interval: 5 },
        );
        actions.push({
          kind: 'source',
          order: back.order,
          frame: relative(back.frame),
          changes: [{ trackId: drumTrackId, source: { kind: 'score' } }],
        });
      }
      if (clipsOnly) {
        actions.push({
          kind: 'source',
          frame: 0,
          order: requested.effective!.order,
          changes: [
            { trackId: drumTrackId, source: { kind: 'clip', sceneId, clipId: drumClipId } },
            { trackId: leadTrackId, source: { kind: 'clip', sceneId, clipId: fixture.leadClipId } },
          ],
        });
        const through = (await observed()).frame + 256n * BigInt(quantum);
        await vi.waitFor(async () => expect((await observed()).frame).toBeGreaterThan(through), {
          interval: 10,
        });
        expect(
          await shared.command({ ...shared.status().fence!, type: 'stop-all-clips' }, true),
        ).toEqual({ ok: true });
        const stopped = await vi.waitFor(
          async () => {
            const result = (await applied()).find(({ kind }) => kind === 'stop-all-clips');
            expect(result?.effective).toBeDefined();
            return result!;
          },
          { interval: 10 },
        );
        actions.push({
          kind: 'source',
          frame: relative(stopped.effective!.frame),
          order: stopped.effective!.order,
          changes: [drumTrackId, leadTrackId].map((trackId) => ({
            trackId,
            source: { kind: 'stopped' },
          })),
        });
        // Keep the 200 ms release and the following delay taps in the capture.
        // A fixed 384 blocks only covers 128 ms at 192 kHz.
        const tailFrames = Math.max(384 * quantum, Math.ceil(rate * 0.4));
        const tail = stopped.effective!.frame + BigInt(tailFrames);
        await vi.waitFor(async () => expect((await observed()).frame).toBeGreaterThan(tail), {
          interval: 10,
          timeout: 3000,
        });
      } else {
        await vi.waitFor(() => expect(shared.status().transport).toBe('stopped'), {
          timeout: 8000,
        });
      }
      if (clipsOnly || lifetime === 'alwaysOn') {
        expect(
          await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true),
        ).toEqual({ ok: true });
      }
      await vi.waitFor(() => expect(existsSync(`${masterPath}.actions.json`)).toBe(true), {
        timeout: 3000,
      });
      const captured = JSON.parse(await readFile(`${masterPath}.actions.json`, 'utf8')) as {
        orchestra: readonly CapturedOrchestraAction[];
        overflow: boolean;
      };
      expect(captured.overflow).toBe(false);
      if (trackEdit) {
        expect(captured.orchestra.slice(1)).toMatchObject([
          { operation: 'install', body: trackBody, trackId: drumTrackId },
          { operation: 'withdraw', trackId: drumTrackId },
        ]);
        for (const event of captured.orchestra.slice(1))
          actions.push({ ...event, frame: relative(BigInt(event.frame)) });
      } else if (retirement) {
        expect(captured.orchestra.slice(1)).toMatchObject([
          { operation: 'withdraw', publicId: +leadId },
          { operation: 'install', publicId: +leadId, body: revision },
        ]);
        for (const event of captured.orchestra.slice(1))
          actions.push({ ...event, frame: relative(BigInt(event.frame)) });
      } else expect(captured.orchestra).toHaveLength(1);
      expect(captured.orchestra.slice(0, 1)).toEqual([
        {
          kind: 'orchestra',
          frame: expect.any(String),
          order: expect.any(Number),
          publicId: +leadId,
          body: revision,
        },
      ]);
      const change = {
        ...captured.orchestra[0]!,
        frame: relative(BigInt(captured.orchestra[0]!.frame)),
      };
      const raw = await readFile(masterPath);
      expect(raw.subarray(0, 8).toString()).toBe('BLUEMAST');
      const audio = format(raw);
      expect(audio.sampleRate).toBe(rate);
      expect(audio.channels).toBe(channels);
      if (channels > 2) {
        // Only the accepted revision can produce sound beyond the stereo pair.
        for (let lane = 2; lane < channels; lane++) {
          let index = lane;
          while (index < audio.samples.length && audio.samples[index] === 0) index += channels;
          expect(index, `No signal on channel ${lane + 1}`).toBeLessThan(audio.samples.length);
        }
      }
      // Clips has no authored end. Its manually closed capture supplies the
      // exclusive stream endpoint as well as the explicitly recorded releases.
      const performedEnd = clipsOnly
        ? audio.samples.length / audio.channels - Number(origin)
        : endFrame;
      const render = async (name: string, orchestra: typeof change) => {
        const evidence = [...actions, orchestra].sort(
          (a, b) => a.frame - b.frame || a.order - b.order,
        );
        const reference = buildSharedPlaybackReference(
          data,
          {
            initialBeat: 0,
            scoreParticipating: !clipsOnly,
            // Record the independent startup layout, including silent positions.
            // Csound assigns named BlueMixer to the first free instrument number.
            orchestraReservations: trackEdit
              ? [
                  ...[3, 4, 5, 6].map((publicId) => ({ publicId })),
                  { publicId: 7, trackId: drumTrackId },
                  { publicId: 8, trackId: leadTrackId },
                ]
              : undefined,
            endFrame: performedEnd,
            actions: evidence,
            revisions: acceptedScoreRevision
              ? new Map([[acceptedScoreRevision, revised]])
              : undefined,
          },
          undefined,
          Number(origin),
        );
        const stockDirectory = join(directory, name);
        await mkdir(stockDirectory);
        await writeFile(join(stockDirectory, 'render.csd'), reference.csdText);
        await run(
          'csound',
          ['-d', '-m0', '--format=wav:double', '-o', 'render.wav', 'render.csd'],
          { cwd: stockDirectory },
        );
        return decodeWavFile(join(stockDirectory, 'render.wav'));
      };
      assertExactRenderAudio(await render('correct-orchestra', change), audio);
      if (!startupDependencies) {
        const wrong = await render('wrong-owner', { ...change, publicId: +drumId });
        expect(() => assertExactRenderAudio(wrong, audio)).toThrow(/frame \d+/);
      }
      // A late restore must suppress the remaining eligible onsets even if
      // the first edit and retirement happened between consecutive attacks.
      if (retirement) {
        const restore = actions.findIndex(
          (action) => action.kind === 'orchestra' && action.operation === 'install',
        );
        expect(restore).toBeGreaterThanOrEqual(0);
        actions[restore] = { ...actions[restore]!, frame: performedEnd - quantum };
      }
      const late = await render(
        'wrong-time',
        retirement ? change : { ...change, frame: performedEnd - quantum },
      );
      expect(() => assertExactRenderAudio(late, audio)).toThrow(/frame \d+/);
    } finally {
      await shared.dispose();
      await bridge.stopEngine(false);
      await media.dispose();
      if (!evidenceRoot) await rm(directory, { recursive: true, force: true });
    }
  },
  20_000,
);
