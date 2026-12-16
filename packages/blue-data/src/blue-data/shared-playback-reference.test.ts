import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it, vi } from 'vite-plus/test';
import { Parameter } from '../automation/parameter';
import { Effect } from '../mixer/effect';
import type { Mixer } from '../mixer/mixer';
import { AudioClip } from '../score/audio/audio-clip';
import { createAudioLayoutManifest } from '../score/audio/audio-layout';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { GenericScore } from '../sound-objects/generic-score';
import type { PianoRoll } from '../sound-objects/piano-roll';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';
import { assertExactRenderAudio, decodeWavFile } from '../test-support/csd-render-fixtures';
import {
  createSharedPlaybackProject,
  createSharedPlaybackStemWav,
} from '../test-support/shared-playback-project';
import * as csdPolicy from './csd-policy';
import {
  makeLiveOrchestraFixture,
  orchestraTestBodies,
  orchestraTestTiming,
} from './live-orchestra-test-fixtures';
import {
  buildSharedPlaybackReference,
  type PerformedScoreAction,
  type PerformedScoreTimeline,
  type PerformedTimelineAction,
} from './shared-playback-reference';

function renderStock(text: string, name: string, dir: string) {
  const input = join(dir, `${name}.csd`);
  const output = join(dir, `${name}.wav`);
  writeFileSync(input, text);
  const result = spawnSync('csound', ['-d', '-m0', '--format=wav:double', '-o', output, input], {
    cwd: dir,
    encoding: 'utf8',
  });
  expect(result.status, result.stdout + result.stderr).toBe(0);
  return decodeWavFile(output);
}

describe('stock performed Score reference', () => {
  it.each([
    ['reader phase', 'kOutputFrame init 0', 'kOutputFrame = 0'],
    [
      'reader activation',
      'aBlueClipRight BlueAudioClipRead ',
      'aBlueClipRight  BlueAudioClipRead ',
    ],
    ['reader gain', '* (aBlueClipFade * ', '* (aBlueClipFade  * '],
  ])('rejects a changed stock %s template during reference construction', (_case, from, to) => {
    const stemPath = 'original.wav';
    const { data, stemTrackId } = createSharedPlaybackProject({ stemPath });
    const clip = (data.getScore()[1] as TrackLayerGroup)[2]![0] as AudioClip;
    clip.setTransposeSemitones(2);
    clip.setGainDb(-3);
    const original = csdPolicy.buildPerformedDiskCSD;
    const mocked = vi.spyOn(csdPolicy, 'buildPerformedDiskCSD').mockImplementation((...args) => {
      const result = original(...args);
      const csdText = result.csdText.replace(from, to);
      expect(csdText).not.toBe(result.csdText);
      return { ...result, csdText };
    });
    try {
      expect(() =>
        buildSharedPlaybackReference(
          data,
          [{ frame: 48_000, changes: [{ trackId: stemTrackId!, source: { kind: 'stopped' } }] }],
          createAudioLayoutManifest({
            [stemPath]: {
              filePath: stemPath,
              channels: 2,
              status: 'verified',
              sampleRate: 48_000,
              frameCount: 16 * 48_000,
            },
          }),
        ),
      ).toThrow(/unexpected stock .* template/i);
    } finally {
      mocked.mockRestore();
    }
  });

  it('reproduces the independent ordinary Disk CSD for an empty action record', () => {
    const { data } = createSharedPlaybackProject();
    expect(buildSharedPlaybackReference(data, []).csdText).toBe(data.toDiskCSD());
  });

  it('uses Global Score BPM for elapsed-time placements and repeated legacy clips', () => {
    const stemPath = 'legacy-stem.wav';
    const { data, groupId, stemTrackId, sceneId } = createSharedPlaybackProject({ stemPath });
    const score = data.getScore();
    score.getTimeContext().getTempoMap().setEnabled(false);
    data.getGlobalOrcSco().setGlobalSco('t 0 120');
    const group = score.find(
      (layer) => layer instanceof TrackLayerGroup && layer.getUniqueId() === groupId,
    ) as TrackLayerGroup;
    const track = group.find((entry) => entry.getUniqueId() === stemTrackId)!;
    const stem = track[0] as AudioClip;
    stem.setStartTime(TimePosition.seconds(0.5));
    stem.setSubjectiveDuration(TimeDuration.seconds(1));
    stem.setFadeIn(0);
    stem.setFadeOut(0);
    const clip = AudioClip.copyFrom(stem);
    clip.setStartTime(TimePosition.beats(0));
    data.getClips().setCell(sceneId, {
      kind: 'clip',
      id: 'legacy-stem-loop',
      groupId,
      trackId: stemTrackId!,
      mode: 'loop',
      item: clip,
    });
    const actions: PerformedScoreAction[] = [
      {
        frame: 96_000,
        changes: [
          { trackId: stemTrackId!, source: { kind: 'clip', sceneId, clipId: 'legacy-stem-loop' } },
        ],
      },
      { frame: 192_000, changes: [{ trackId: stemTrackId!, source: { kind: 'stopped' } }] },
    ];
    const untouched = buildSharedPlaybackReference(data, []).csdText;
    const originalRow = untouched.split('\n').find((line) => /^i.*legacy-stem\.wav/.test(line));
    expect(originalRow?.trim().split(/\s+/).slice(1, 3).map(Number)).toEqual([1, 2]);
    const reference = buildSharedPlaybackReference(data, actions);
    expect(reference.notes.filter(({ trackId }) => trackId === stemTrackId)).toMatchObject([
      { startBeat: 1, duration: 2 },
      { startBeat: 4, duration: 2 },
      { startBeat: 6, duration: 2 },
    ]);
    expect(reference.csdText.match(/^t /gm)).toHaveLength(1);
    expect(data.getGlobalOrcSco().getGlobalSco()).toBe('t 0 120');
    expect(score.getTimeContext().getTempoMap().isEnabled()).toBe(false);
  });

  const version = spawnSync('csound', ['--version'], { encoding: 'utf8' });
  const stock =
    version.status === 0 &&
    /Csound version 7\.0 \(double samples\)/.test(version.stdout + version.stderr);
  const stockOrchestra =
    version.status === 0 &&
    /Csound version 7\.\d+(?:\.\d+)? \(double samples\)/.test(version.stdout + version.stderr);

  it('retains project and instrument startup tables exactly once when replacing tempo and voices', () => {
    const { data, lead, leadId } = makeLiveOrchestraFixture({ mixing: false });
    const { editFrame, endFrame } = orchestraTestTiming;
    data.getTableSet().setTables('f 101 0 16 10 1');
    data.getGlobalOrcSco().setGlobalSco('f102 0.0 8 -2 0.2 0.3 ; levels\nt 0 120');
    lead.setGlobalSco('f 103 0 16 10 0.5');
    const result = buildSharedPlaybackReference(data, {
      initialBeat: 0,
      scoreParticipating: true,
      endFrame,
      actions: [
        {
          kind: 'orchestra',
          frame: editFrame,
          publicId: +leadId,
          order: 0,
          body: 'iLevel table 0, 102\n' + orchestraTestBodies.revision,
        },
      ],
    });
    expect(result.csdText.match(/^f *10[123] .+$/gm)).toEqual([
      'f 101 0 16 10 1',
      'f102 0.0 8 -2 0.2 0.3 ; levels',
      'f 103 0 16 10 0.5',
    ]);
    expect(result.csdText).toContain('iLevel table 0, 102');
    expect(result.csdText.match(/^t .+$/gm)).toHaveLength(1);
  });

  it('uses the accepted cold owner and refuses to retarget already scheduled notes after reuse', () => {
    const { data, leadId } = makeLiveOrchestraFixture({ mixing: false });
    data.getArrangement().removeInstrumentById(leadId);
    const { editFrame, endFrame, quantum } = orchestraTestTiming;
    const first = { kind: 'orchestra', publicId: +leadId, order: 0, ownerKey: leadId } as const;
    const timeline: PerformedScoreTimeline = {
      initialBeat: 0,
      scoreParticipating: true,
      endFrame,
      actions: [
        { ...first, operation: 'install', body: orchestraTestBodies.lead, frame: editFrame },
        { ...first, operation: 'withdraw', body: '', frame: 300 * quantum },
        {
          ...first,
          operation: 'install',
          body: orchestraTestBodies.revision,
          ownerKey: '32768',
          frame: 384 * quantum,
        },
      ],
    };
    const result = buildSharedPlaybackReference(data, timeline);
    expect(
      result.notes
        .filter(({ target }) => Math.trunc(target) === +leadId)
        .map(({ onFrame, target }) => [onFrame, target]),
    ).toEqual([128, 129, 252].map((block) => [block * quantum, 2.125]));
    expect(result.csdText).toContain('p4 + p1 * 0.125 + p2 * 7 + p3 * 3');
    expect(() =>
      buildSharedPlaybackReference(data, {
        ...timeline,
        actions: [
          ...timeline.actions,
          { ...first, operation: 'withdraw', body: '', frame: 400 * quantum },
        ],
      }),
    ).toThrow(/stale owner/);
  });

  it('retargets future assignable Clip notes on a Track at the edit boundary and restores their original p1 when cleared', () => {
    const { data, leadTrack, leadClipId, sceneId } = makeLiveOrchestraFixture({ mixing: false });
    const { quantum } = orchestraTestTiming;
    const trackId = leadTrack.getUniqueId();
    const first = { kind: 'orchestra', trackId, publicId: 3, order: 0, ownerKey: '3' } as const;
    const result = buildSharedPlaybackReference(data, {
      initialBeat: 0,
      scoreParticipating: false,
      endFrame: 176 * quantum,
      actions: [
        {
          kind: 'source',
          frame: 64 * quantum,
          order: 0,
          changes: [{ trackId, source: { kind: 'clip', sceneId, clipId: leadClipId } }],
        },
        { ...first, operation: 'install', body: orchestraTestBodies.revision, frame: 80 * quantum },
        { ...first, operation: 'withdraw', body: '', frame: 115 * quantum },
        {
          kind: 'source',
          frame: 145 * quantum,
          order: 0,
          changes: [{ trackId, source: { kind: 'stopped' } }],
        },
      ],
    });
    expect(result.notes.map(({ onFrame, target }) => [onFrame, target])).toEqual([
      [64 * quantum, 2.125],
      [80 * quantum, 3.125],
      [128 * quantum, 2.125],
      [144 * quantum, 2.125],
    ]);
  });

  it.runIf(stockOrchestra || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'keeps the original p1 and routed release on a held voice when a new note uses the renumbered owner',
    () => {
      expect(stockOrchestra).toBe(true);
      const { data, leadId, leadTrack } = makeLiveOrchestraFixture();
      const { editFrame, endFrame, quantum, sampleRate } = orchestraTestTiming;
      const newAddress = 3;
      const revision = data.deepCopy('history');
      revision.getArrangement().updateAssignment(leadId, { nextArrangementId: String(newAddress) });
      const revisionTrack = (project: typeof data) =>
        project
          .getScore()
          .find((group): group is TrackLayerGroup => group instanceof TrackLayerGroup)!
          .find((track) => track.getUniqueId() === leadTrack.getUniqueId())!;
      const lead = revisionTrack(revision);
      const newAttack = new GenericScore();
      newAttack.setTimeBehavior(TimeBehavior.NONE);
      newAttack.setSubjectiveDuration(TimeDuration.beats(1));
      newAttack.setScoreText(`i3.125 ${(140 * quantum * 2) / sampleRate} .125 275 .25`);
      lead.push(newAttack);
      const timeline: PerformedScoreTimeline = {
        initialBeat: 0,
        scoreParticipating: true,
        endFrame,
        orchestraReservations: [{ publicId: newAddress }],
        revisions: new Map([[1n, revision]]),
        actions: [
          {
            kind: 'orchestra',
            operation: 'renumber',
            frame: editFrame,
            order: 0,
            publicId: newAddress,
            previousPublicId: Number(leadId),
            ownerKey: leadId,
            body: orchestraTestBodies.lead,
          },
          { kind: 'revision', revision: 1n, frame: editFrame, order: 1 },
        ],
      };
      const expected = buildSharedPlaybackReference(data, timeline);
      expect(leadTrack[0]!.saveAsXML().toXml()).toBe(lead[0]!.saveAsXML().toXml());
      expect(
        expected.notes.filter(({ target }) => target === 2.125).map(({ onFrame }) => onFrame),
      ).toEqual([16 * quantum, 127 * quantum]);
      expect(
        expected.notes.filter(({ target }) => target === 3.125).map(({ onFrame }) => onFrame),
      ).toEqual([140 * quantum]);
      const invalid = revision.deepCopy('history');
      revisionTrack(invalid).shift();
      const earlyRelease = buildSharedPlaybackReference(data, {
        ...timeline,
        revisions: new Map([[1n, invalid]]),
      });
      const dir = mkdtempSync(join(tmpdir(), 'blue-reference-renumber-'));
      try {
        const actual = renderStock(expected.csdText, 'full-release', dir);
        const wrong = renderStock(earlyRelease.csdText, 'wrong-release', dir);
        expect(() => assertExactRenderAudio(actual, wrong)).toThrow(/frame \d+/);
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    },
  );

  it.runIf(stockOrchestra || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1').each([
    ['score', false],
    ['score', true],
    ['clips', false],
    ['clips', true],
    ['mixed', false],
    ['mixed', true],
  ] as const)(
    'restores authored field and release behavior across a %s Orchestra edit (mixing %s)',
    (mode, mixing) => {
      expect(stockOrchestra).toBe(true);
      const { data, leadId, leadTrack, drumTrack, leadClipId, drumClipId, sceneId } =
        makeLiveOrchestraFixture({ mixing });
      const { editFrame, quantum, endFrame } = orchestraTestTiming;
      const launch: PerformedTimelineAction = {
        kind: 'source',
        frame: 64 * quantum,
        order: 0,
        changes: [
          {
            trackId: leadTrack.getUniqueId(),
            source: { kind: 'clip', sceneId, clipId: leadClipId },
          },
          ...(mode === 'clips'
            ? [
                {
                  trackId: drumTrack.getUniqueId(),
                  source: { kind: 'clip' as const, sceneId, clipId: drumClipId },
                },
              ]
            : []),
        ],
      };
      const opening: PerformedScoreTimeline = {
        initialBeat: 0,
        scoreParticipating: mode !== 'clips',
        endFrame,
        actions: mode === 'score' ? [] : [launch],
      };
      const edit = {
        kind: 'orchestra' as const,
        frame: editFrame,
        order: 0,
        publicId: +leadId,
        body: orchestraTestBodies.revision,
      };
      const warmup = 4 * quantum;
      const prior = [[+`${leadId}.125`, 0, quantum / orchestraTestTiming.sampleRate, 219, 0.01]];
      const unchanged = buildSharedPlaybackReference(data, opening, undefined, warmup, prior);
      const sound = buildSharedPlaybackReference(
        data,
        { ...opening, actions: [...opening.actions, edit] },
        undefined,
        warmup,
        prior,
      );
      const wrong = buildSharedPlaybackReference(
        data,
        { ...opening, actions: [...opening.actions, { ...edit, frame: editFrame + quantum }] },
        undefined,
        warmup,
        prior,
      );
      expect(sound.csdText).not.toMatch(/blueOrchestraVoice|@blue-live-orchestra/);
      expect(sound.csdText).toContain('p4 * 2 + p1 * 0.125 + p2 * 7 + p3 * 3');
      expect(sound.notes.filter(({ target }) => Math.trunc(target) === +leadId)).toEqual(
        unchanged.notes.filter(({ target }) => Math.trunc(target) === +leadId),
      );
      expect(sound.csdText.match(new RegExp(`^\\s*instr ${leadId}\\s`, 'gm'))).toHaveLength(1);
      const dir = mkdtempSync(join(tmpdir(), 'blue-reference-orchestra-'));
      try {
        const baseline = renderStock(unchanged.csdText, 'baseline', dir);
        const performed = renderStock(sound.csdText, 'performed', dir);
        const late = renderStock(wrong.csdText, 'late', dir);
        expect(() => assertExactRenderAudio(baseline, performed)).toThrow(/frame \d+/);
        expect(() => assertExactRenderAudio(performed, late)).toThrow(/frame \d+/);
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    },
  );

  it.runIf(stock || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'keeps the original stock automation clock for an edited owner and gives a fresh copy its own clock',
    () => {
      expect(stock).toBe(true);
      const { data } = createSharedPlaybackProject();
      const opening: PerformedScoreTimeline = {
        initialBeat: 0,
        scoreParticipating: true,
        endFrame: 48_000,
        actions: [{ kind: 'seek', frame: 8_192, order: 0, beat: 14 }],
      };
      const warmup = 64;
      const flat = buildSharedPlaybackReference(data, opening, undefined, warmup).csdText;
      const unchanged = buildSharedPlaybackReference(
        data,
        {
          ...opening,
          actions: [
            { kind: 'mixer', frame: 384, order: 0, mixer: data.getMixer() },
            ...opening.actions,
          ],
        },
        undefined,
        warmup,
      ).csdText;
      const lane = flat.match(/;Param: wet\b[\s\S]*?\b(gk_blue_auto\d+)\s+init\s+p4/)?.[1];
      expect(lane).toMatch(/^gk_blue_auto\d+$/);
      const binding = `gkBlueReferenceEffect0_0 = ${lane}`;
      expect(unchanged).toContain(binding);

      const mixers = data.deepCopy('history').getMixer();
      const [moved] = mixers.getSubChannels()[0]!.getPreEffects().splice(0, 1) as Effect[];
      const master = mixers.getMaster().getPreEffects();
      master.push(moved!);
      const afterMove = mixers.deepCopy('history') as Mixer;
      master.length = 0;
      const afterRemove = mixers.deepCopy('history') as Mixer;
      master.push(moved!, moved!.deepCopy() as Effect);
      const afterRestore = mixers.deepCopy('history') as Mixer;
      const edited = buildSharedPlaybackReference(
        data,
        {
          ...opening,
          actions: [
            ...[afterMove, afterRemove, afterRestore].map((mixer, index) => ({
              kind: 'mixer' as const,
              frame: (index + 1) * 384,
              order: 0,
              mixer,
            })),
            ...opening.actions,
          ],
        },
        undefined,
        warmup,
      ).csdText;
      // The original automation owner survives the move. Undo and Paste
      // both allocate a fresh processor with a current transport clock.
      expect(edited.split(binding)).toHaveLength(3);
      expect(edited).toMatch(/gkBlueReferenceEffect1_0 = gkBlueReferenceDesired\d+/);
      expect(edited).toMatch(/gkBlueReferenceEffect2_0 = gkBlueReferenceDesired\d+/);
      expect(edited).toMatch(/giBlueReferenceLane\d+_0 ftgen/);

      const dir = mkdtempSync(join(tmpdir(), 'blue-reference-mixer-stock-clock-'));
      try {
        const expected = renderStock(flat, 'flat', dir);
        const performed = renderStock(unchanged, 'performed', dir);
        assertExactRenderAudio(expected, performed);
        const held = renderStock(
          unchanged.replaceAll(binding, 'gkBlueReferenceEffect0_0 = 0.15'),
          'held',
          dir,
        );
        expect(() => assertExactRenderAudio(expected, held)).toThrow(/frame \d+/);
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    },
  );

  it.runIf(stock || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'samples an inserted standalone Clips effect on the first block at the running grid beat',
    () => {
      expect(stock).toBe(true);
      const { data, sceneId, bassTrackId, bassFillClipId } = createSharedPlaybackProject();
      const returnEffect = data.getMixer().getSubChannels()[0]!.getPreEffects()[0] as Effect;
      returnEffect.getParameters()[0]!.setAutomationEnabled(false);
      const addFrame = 4_096;
      const pasteFrame = 10_752;
      const quantum = 64;
      const framesPerBeat = 24_000;
      const endFrame = pasteFrame + 1_024;
      const addedMixer = data.getMixer().deepCopy('history') as Mixer;
      const first = new Effect();
      first.setCode('aout1 = ain1 * 0.5\naout2 = ain2');
      addedMixer.getMaster().getPreEffects().push(first);
      const pastedMixer = addedMixer.deepCopy('history') as Mixer;
      const pasted = new Effect();
      pasted.setCode('aout1 = ain1 * <gain>\naout2 = ain2');
      const gain = new Parameter();
      gain.setName('gain');
      gain.setPoints([
        { time: 0, value: 0.25 },
        { time: 1, value: 0.75 },
      ]);
      gain.setAutomationEnabled(true);
      pasted.addParameter(gain);
      pastedMixer.getMaster().getPreEffects().push(pasted);
      const clock: PerformedScoreTimeline = {
        initialBeat: 0,
        scoreParticipating: false,
        clipTiming: 'standalone',
        endFrame,
        actions: [
          {
            kind: 'source',
            frame: 0,
            order: 0,
            changes: [
              { trackId: bassTrackId, source: { kind: 'clip', sceneId, clipId: bassFillClipId } },
            ],
          },
          { kind: 'mixer', frame: addFrame, order: 0, mixer: addedMixer },
        ],
      };
      const timeline = (frame: number): PerformedScoreTimeline => ({
        ...clock,
        actions: [...clock.actions, { kind: 'mixer', frame, order: 0, mixer: pastedMixer }],
      });
      const render = (record: PerformedScoreTimeline, name: string, directory: string) =>
        renderStock(
          buildSharedPlaybackReference(data, record).csdText,
          name,
          directory,
        ).samples.subarray(0, endFrame * 2);
      const directory = mkdtempSync(join(tmpdir(), 'blue-reference-standalone-'));
      try {
        const beforePaste = render(clock, 'omitted-paste', directory);
        const actual = render(timeline(pasteFrame), 'adopted-paste', directory);
        const late = render(timeline(pasteFrame + quantum), 'late-paste', directory);
        expect(actual).toHaveLength(endFrame * 2);
        const expected = beforePaste.map((sample, index) => {
          const sampleFrame = Math.floor(index / 2);
          const blockFrame = Math.floor(sampleFrame / quantum) * quantum;
          if (index % 2 !== 0 || blockFrame < pasteFrame) return sample;
          const wet = sample * (0.25 + (blockFrame / framesPerBeat) * 0.5);
          if (blockFrame >= pasteFrame + 480) return wet;
          const progress = Math.min(1, (sampleFrame - pasteFrame) / 479);
          return sample + (wet - sample) * progress;
        });
        expect(actual).toEqual(expected);
        expect(actual.findIndex((sample, index) => sample !== late[index])).toBe(
          (pasteFrame + 1) * 2,
        );
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it.runIf(stock || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'releases Score and Clip together at the applied Stop before shutdown',
    () => {
      expect(stock, version.stdout + version.stderr).toBe(true);
      const { data, sceneId, bassTrackId, bassFillClipId } = createSharedPlaybackProject();
      const stopFrame = 1_024;
      const endFrame = stopFrame + 1_024;
      const source: PerformedTimelineAction = {
        kind: 'source',
        frame: 0,
        order: 0,
        changes: [
          { trackId: bassTrackId, source: { kind: 'clip', sceneId, clipId: bassFillClipId } },
        ],
      };
      const reference = (frame: number) =>
        buildSharedPlaybackReference(data, {
          initialBeat: 0,
          scoreParticipating: true,
          endFrame,
          actions: [source, { kind: 'stop', frame, order: 0 }],
        });
      const stopped = reference(stopFrame);
      expect(stopped.notes).toEqual(
        expect.arrayContaining([
          expect.objectContaining({ trackId: bassTrackId, releaseFrame: stopFrame }),
          expect.objectContaining({ trackId: 'fixture-drums', releaseFrame: stopFrame }),
        ]),
      );
      const dir = mkdtempSync(join(tmpdir(), 'blue-reference-shared-stop-'));
      try {
        const correct = renderStock(stopped.csdText, 'stopped', dir);
        const late = renderStock(reference(stopFrame + 64).csdText, 'late', dir);
        const firstDifference = Math.floor(
          correct.samples.findIndex((sample, index) => sample !== late.samples[index]) / 2,
        );
        expect(firstDifference).toBeGreaterThanOrEqual(stopFrame);
        expect(firstDifference).toBeLessThan(stopFrame + 64);
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    },
  );

  it('separates half-block scheduling from the authored audible fields', () => {
    const { data, bassTrackId, drumsTrackId } = createSharedPlaybackProject();
    data.setRenderStartTime(14);
    data.setRenderEndTime(32);
    const frame = 48_000;
    const changes = [{ trackId: bassTrackId, source: { kind: 'stopped' as const } }];
    for (const warmup of [0, 896]) {
      for (const reference of [
        buildSharedPlaybackReference(data, [{ frame, changes }], undefined, warmup),
        buildSharedPlaybackReference(
          data,
          {
            initialBeat: 14,
            scoreParticipating: true,
            endFrame: 432_000,
            actions: [{ kind: 'source', frame, order: 0, changes }],
          },
          undefined,
          warmup,
        ),
      ]) {
        const authored = reference.notes.find(
          (note) => note.trackId === drumsTrackId && note.startBeat === 17.5,
        );
        expect(authored).toMatchObject({ onFrame: 420_032, duration: 0.5 });
        const row = reference.csdText.match(/^i1\.125\t([^\t]+)\t([^\t]+)\t149\t0\.12$/m);
        expect(Number(row?.[1])).toBeGreaterThan(17.5 + warmup / 24_000);
        expect(Math.round(((Number(row?.[1]) + Number(row?.[2])) * 24_000) / 64) * 64).toBe(
          432_000 + warmup,
        );
        expect(reference.csdText).toContain(
          'iBlueReferenceStart = 8.75\niBlueReferenceDuration = 0.25',
        );
      }
    }
  });
  it.runIf(stock || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'resumes Sync with the same spectrum as an independently opened stock reader',
    () => {
      expect(stock, version.stdout + version.stderr).toBe(true);
      const dir = mkdtempSync(join(tmpdir(), 'blue-performed-sync-resume-'));
      try {
        const stemPath = 'Original.wav';
        writeFileSync(join(dir, stemPath), createSharedPlaybackStemWav(44_100));
        const { data, stemTrackId } = createSharedPlaybackProject({ stemPath });
        const group = data.getScore()[1] as TrackLayerGroup;
        const clip = group[2]![0] as AudioClip;
        clip.editTiming(data.getScore().getTimeContext(), {
          kind: 'fitBpm',
          startSeconds: 0.375,
          endSeconds: 15.625,
          mode: 'sync',
          bpm: 135,
        });
        clip.setReverse(true);
        clip.setTransposeSemitones(2);
        clip.setDetuneCents(-13);
        data.setRenderStartTime(14);
        data.setRenderEndTime(32);
        const warmupFrames = 896;
        const returnedFrame = 240_000;
        const reference = buildSharedPlaybackReference(
          data,
          [
            {
              frame: 48_000,
              beat: 16,
              changes: [{ trackId: stemTrackId!, source: { kind: 'stopped' } }],
            },
            {
              frame: returnedFrame,
              beat: 24,
              changes: [{ trackId: stemTrackId!, source: { kind: 'score' } }],
            },
          ],
          createAudioLayoutManifest({
            [stemPath]: {
              filePath: stemPath,
              channels: 2,
              status: 'verified',
              sampleRate: 44_100,
              frameCount: 16 * 44_100,
            },
          }),
          warmupFrames,
        );
        const target = reference.notes.find(({ trackId }) => trackId === stemTrackId)!.target;
        const bus = reference.csdText.match(/^(ga_bluemix_\d+_0) \+= aBlueClipOutL$/m)![1];
        const stemOnly = reference.csdText.replace(
          'outc ga_bluesub_Master_0, ga_bluesub_Master_1',
          `outc ${bus}, ${bus}`,
        );
        const firstStem = new RegExp(`^i${target}\\t0\\.[^\\n]+\\n`, 'm');
        expect(stemOnly).toMatch(firstStem);
        const resumed = renderStock(stemOnly, 'resumed', dir);
        const fresh = renderStock(stemOnly.replace(firstStem, ''), 'fresh', dir);
        const offset = (returnedFrame + warmupFrames) * 2;
        expect(resumed.samples.subarray(offset).some((sample) => sample !== 0)).toBe(true);
        assertExactRenderAudio(
          { ...fresh, samples: fresh.samples.subarray(offset) },
          {
            ...resumed,
            samples: resumed.samples.subarray(offset),
          },
        );
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    },
  );
  it.runIf(stock || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'replays Score join, seek, wrap, and revision without restarting the Clip or mixer',
    () => {
      expect(stock, version.stdout + version.stderr).toBe(true);
      const { data, sceneId, bassTrackId, drumsTrackId, bassFillClipId } =
        createSharedPlaybackProject();
      const revision = data.deepCopy('history');
      const tracks = revision.getScore()[1] as TrackLayerGroup;
      (tracks[1]![0] as PianoRoll)
        .getNotes()[2]!
        .setNoteTemplate('i <INSTR_ID> <START> <DUR> 401 0.19');
      const timeline: PerformedScoreTimeline = {
        initialBeat: 0,
        scoreParticipating: false,
        endFrame: 432_000,
        revisions: new Map([[2n, revision]]),
        actions: [
          {
            kind: 'source',
            frame: 0,
            order: 0,
            changes: [
              { trackId: bassTrackId, source: { kind: 'clip', sceneId, clipId: bassFillClipId } },
            ],
          },
          { kind: 'join-score', frame: 96_000, order: 0, beat: 4 },
          { kind: 'seek', frame: 144_000, order: 0, beat: 15 },
          { kind: 'wrap', frame: 312_000, nominalFrame: 312_014, order: 0, beat: 0 },
          { kind: 'revision', frame: 336_000, order: 0, revision: 2n },
        ],
      };
      const reference = buildSharedPlaybackReference(data, timeline);
      const bass = reference.notes.filter((note) => note.trackId === bassTrackId);
      expect(bass.map((note) => note.startBeat)).toEqual([
        0, 0, 1.375, 4, 8, 8, 9.375, 12, 16, 16, 17.375,
      ]);
      const drums = reference.notes.filter((note) => note.trackId === drumsTrackId);
      expect(drums).toEqual(
        expect.arrayContaining([
          expect.objectContaining({ startBeat: 4, onFrame: 96_000 }),
          expect.objectContaining({ startBeat: 6.5, onFrame: 156_032 }),
          expect.objectContaining({ startBeat: 312_014 / 24_000, onFrame: 312_000 }),
          expect.objectContaining({ startBeat: 408_014 / 24_000, onFrame: 408_000 }),
        ]),
      );
      expect(reference.csdText).toContain(`i1.125\t${408_014 / 24_000}\t0.125\t401\t0.19`);
      const wet = Number(reference.csdText.match(/\binstr\s+(\d+)\s*;Param: wet/)?.[1]);
      const wetNotes = reference.notes.filter((note) => note.target === wet);
      expect(wetNotes.slice(0, 3)).toEqual([
        expect.objectContaining({ startBeat: 4, duration: 8, releaseFrame: 144_000 }),
        expect.objectContaining({ startBeat: 6, duration: 9, releaseFrame: 312_000 }),
        expect.objectContaining({
          startBeat: 312_014 / 24_000,
          duration: 12,
          releaseFrame: 432_000,
        }),
      ]);

      const dir = mkdtempSync(join(tmpdir(), 'blue-performed-timeline-'));
      try {
        const audio = renderStock(reference.csdText, 'timeline', dir);
        expect(audio.samples.length).toBe((432_000 + 96_000) * 2);
        expect(audio.samples.subarray(480_000 * 2).some((sample) => sample !== 0)).toBe(true);
        const warmupFrames = 19_200;
        const cold = buildSharedPlaybackReference(data, timeline, undefined, warmupFrames);
        const warm = buildSharedPlaybackReference(data, timeline, undefined, warmupFrames, [
          [1.125, 0, 0.05, 211, 0.28],
        ]);
        const withoutPrior = renderStock(cold.csdText, 'no-prior-input', dir);
        const withPrior = renderStock(warm.csdText, 'with-prior-input', dir);
        expect(withPrior.samples.length).toBe((432_000 + 96_000 + warmupFrames) * 2);
        const afterJoin = (96_000 + warmupFrames) * 2;
        expect(withPrior.samples.subarray(afterJoin, afterJoin + 4_096)).not.toEqual(
          withoutPrior.samples.subarray(afterJoin, afterJoin + 4_096),
        );
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    },
  );
  it.runIf(stock || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'reopens original Score media at the selected starting beat and after a seek',
    () => {
      expect(stock, version.stdout + version.stderr).toBe(true);
      const dir = mkdtempSync(join(tmpdir(), 'blue-performed-readers-'));
      try {
        const stemPath = join(dir, 'original-stem.wav');
        writeFileSync(stemPath, createSharedPlaybackStemWav());
        const { data, stemTrackId } = createSharedPlaybackProject({ stemPath });
        data.setRenderStartTime(8);
        const reference = buildSharedPlaybackReference(
          data,
          {
            initialBeat: 8,
            scoreParticipating: true,
            endFrame: 192_000,
            actions: [{ kind: 'seek', frame: 96_000, order: 0, beat: 16 }],
          },
          {
            observations: new Map(),
            playbackPaths: new Map([
              [stemPath, process.platform === 'win32' ? stemPath.replaceAll('\\', '/') : stemPath],
            ]),
          },
        );
        const readers = reference.notes.filter((note) => note.trackId === stemTrackId);
        expect(reference.csdText).toMatch(/^gk_blue_auto\d+ init 0\.3166666667$/m);
        expect(readers).toEqual([
          expect.objectContaining({ startBeat: 0, duration: 24, releaseFrame: 96_000 }),
          expect.objectContaining({ startBeat: 4, duration: 16, releaseFrame: 192_000 }),
        ]);
        const readerRows = reference.csdText
          .split('\n')
          .filter(
            (line) =>
              line.startsWith(`i${readers[0]!.target}\t`) && line.includes('original-stem.wav'),
          );
        expect(readerRows.map((row) => Number(row.split('\t')[5]))).toEqual([4, 8]);
        const audio = renderStock(reference.csdText, 'media-entry', dir);
        expect(audio.samples.length).toBe((192_000 + 96_000) * 2);
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    },
  );
  it.runIf(stock || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'applies the final automation anchor on the first bounded tail frame',
    () => {
      expect(stock, version.stdout + version.stderr).toBe(true);
      const { data } = createSharedPlaybackProject();
      data.setRenderStartTime(14);
      data.setRenderEndTime(32);
      const endFrame = 432_000;
      const reference = buildSharedPlaybackReference(data, {
        initialBeat: 14,
        scoreParticipating: true,
        endFrame,
        actions: [],
      });
      const wet = Number(reference.csdText.match(/\binstr\s+(\d+)\s*;Param: wet/)?.[1]);
      expect(reference.notes).toContainEqual(
        expect.objectContaining({ target: wet, onFrame: endFrame }),
      );
      const finalAnchor = `i${wet}\t18.0\t0.0001\t0.32\t0.32`;
      expect(reference.csdText).toContain(finalAnchor);
      const dir = mkdtempSync(join(tmpdir(), 'blue-performed-tail-'));
      try {
        const expected = renderStock(reference.csdText, 'with-anchor', dir);
        const dropped = renderStock(
          reference.csdText.replace(finalAnchor, ''),
          'dropped-anchor',
          dir,
        );
        expect(expected.samples.length).toBe((endFrame + 96_000) * 2);
        expect(() => assertExactRenderAudio(expected, dropped)).toThrow(`frame ${endFrame}`);
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    },
  );
  it.runIf(stock || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'preserves an authored synth voice through the bounded mixer endpoint',
    () => {
      expect(stock, version.stdout + version.stderr).toBe(true);
      const { data } = createSharedPlaybackProject({ sampleRate: 44_100 });
      data.setRenderStartTime(14);
      data.setRenderEndTime(16.001);
      const warmupFrames = 128;
      const reference = buildSharedPlaybackReference(
        data,
        {
          initialBeat: 14,
          scoreParticipating: true,
          endFrame: 44_096,
          actions: [],
        },
        undefined,
        warmupFrames,
      );
      expect(reference.notes).toContainEqual(
        expect.objectContaining({
          target: 32,
          onFrame: 0,
          duration: 12,
          releaseFrame: undefined,
        }),
      );
      const dir = mkdtempSync(join(tmpdir(), 'blue-performed-tail-limit-'));
      try {
        const capped = renderStock(reference.csdText, 'capped', dir);
        const continued = renderStock(
          reference.csdText.replace(/^i"BluePerformedReferenceEnd".*$/m, ''),
          'continued',
          dir,
        );
        const endFrame = 132_352 + warmupFrames;
        expect(capped.samples.length).toBe(endFrame * 2);
        expect(continued.samples.length).toBeGreaterThan(capped.samples.length);
        expect(capped.samples.subarray(-128).some((sample) => sample !== 0)).toBe(true);
        assertExactRenderAudio(capped, {
          ...continued,
          samples: continued.samples.subarray(0, endFrame * 2),
        });
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    },
  );
  it.runIf(stock || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'keeps simultaneous same-p1 voices separate and detects a dropped release in PCM',
    () => {
      expect(stock, version.stdout + version.stderr).toBe(true);
      const { data, sceneId, bassTrackId, drumsTrackId, bassFillClipId } =
        createSharedPlaybackProject();
      const actions: PerformedScoreAction[] = [
        {
          frame: 384_000,
          changes: [
            { trackId: bassTrackId, source: { kind: 'clip', sceneId, clipId: bassFillClipId } },
          ],
        },
        { frame: 576_000, changes: [{ trackId: bassTrackId, source: { kind: 'score' } }] },
      ];
      const reference = buildSharedPlaybackReference(data, actions);
      expect(
        reference.notes.find((note) => note.trackId === bassTrackId && note.startBeat === 15),
      ).toMatchObject({ target: 1.125, duration: 4, releaseFrame: 384_000 });
      expect(
        reference.notes.find((note) => note.trackId === drumsTrackId && note.startBeat === 15.5),
      ).toMatchObject({ target: 1.125, duration: 2, releaseFrame: undefined });
      expect(reference.csdText).toContain('i1.125\t15.0\t4');
      expect(reference.csdText).not.toContain('blueClipVoice');

      const dir = mkdtempSync(join(tmpdir(), 'blue-performed-reference-'));
      try {
        const expected = renderStock(reference.csdText, 'expected', dir);
        const dropped = renderStock(
          reference.csdText.replace('turnoff(blueReferenceSelf, kBlueReferenceRelease)', ''),
          'dropped-release',
          dir,
        );
        expect(() => assertExactRenderAudio(expected, dropped)).toThrow(
          /frame.*channel|channel.*frame/i,
        );
        expect(expected.samples.subarray(0, 384_000 * 2)).toEqual(
          dropped.samples.subarray(0, 384_000 * 2),
        );
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    },
  );
});
