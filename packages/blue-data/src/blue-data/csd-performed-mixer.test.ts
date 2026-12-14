import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vite-plus/test';
import { Parameter } from '../automation/parameter';
import { BSBFileSelector } from '../instruments/blue-synth-builder/bsb-file-selector';
import { GenericInstrument } from '../instruments/generic-instrument';
import { OpcodeDefinition } from '../opcodes/opcode-definition';
import { decodeWavFile } from '../test-support/csd-render-fixtures';
import { createSharedPlaybackProject } from '../test-support/shared-playback-project';
import { buildLiveMixerReference } from './csd-performed-mixer';
import { makeLiveMixerFixture, makeLiveMixerMonoFixture } from './live-mixer-test-fixtures';
import { buildSharedPlaybackReference } from './shared-playback-reference';
import { Effect } from '../mixer/effect';
import { makeLiveRoutingFixture } from './live-routing-test-fixtures';

const stock = spawnSync('csound', ['--version'], { encoding: 'utf8' });
const supportsReference =
  stock.status === 0 &&
  /Csound version 7\.[0-9]+(?:\.[0-9]+)? \(double samples\)/.test(stock.stdout + stock.stderr);

function render(csd: string, directory: string, name: string) {
  const csdPath = join(directory, name + '.csd');
  const wavPath = join(directory, name + '.wav');
  writeFileSync(csdPath, csd);
  const result = spawnSync('csound', ['-d', '-m0', '--format=wav:double', '-o', wavPath, csdPath], {
    cwd: directory,
    encoding: 'utf8',
    env: { ...process.env, CSOUND7RC: '' },
  });
  expect(result.status, result.stdout + result.stderr).toBe(0);
  return decodeWavFile(wavPath).samples;
}

describe('stock performed mixer reference', () => {
  it
    .runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')
    .each(['disable', 'remove'])(
    'smooths a Send %s at the edit frame and reaches the exact dry mix after 10 ms',
    (edit) => {
      const { data, lead, room, addSend } = makeLiveRoutingFixture();
      data.getMixer().getSubChannels().push(room);
      const dry = data.toDiskCSD();
      addSend(lead, 'Room', 0.5);
      const closed = data.getMixer().deepCopy('history');
      const source = closed.getChannels()[0]!;
      if (edit === 'disable') source.getSends()[0]!.setEnabled(false);
      else source.getPostEffects().pop();
      const frame = 384;
      const csd = buildLiveMixerReference(data, [{ frame, order: 0, mixer: closed }]);
      const directory = mkdtempSync(join(tmpdir(), 'blue-send-close-'));
      try {
        const baseline = render(dry, directory, 'dry');
        const audio = render(csd, directory, 'edit');
        for (const lane of [0, 1]) {
          const index = frame * 2 + lane;
          const last = audio[index - 2]!;
          const offset = last - baseline[index]!;
          expect(Math.abs(offset)).toBeGreaterThan(1e-6);
          for (const elapsed of [0, 1, 240, 478, 479, 480]) {
            const i = index + elapsed * 2;
            expect(audio[i]).toBeCloseTo(
              baseline[i]! + offset * Math.max(0, 1 - elapsed / 479),
              13,
            );
          }
        }
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it
    .runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')
    .each(['enable', 'add'])(
    'ramps a Send after %s from silence through the normal 5 ms gate',
    (edit) => {
      const { data, lead, room, addSend } = makeLiveRoutingFixture();
      data.getMixer().getSubChannels().push(room);
      const send = addSend(lead, 'Room', 0.5);
      const open = data.getMixer().deepCopy('history');
      const wet = data.toDiskCSD();
      if (edit === 'enable') send.setEnabled(false);
      else lead.getPostEffects().pop();
      const frame = 384;
      const csd = buildLiveMixerReference(data, [{ frame, order: 0, mixer: open }]);
      const directory = mkdtempSync(join(tmpdir(), 'blue-route-gate-'));
      try {
        const dry = render(data.toDiskCSD(), directory, 'closed');
        const full = render(wet, directory, 'open');
        const ramp = render(csd, directory, 'ramp');
        const i = full.findIndex((sample, index) => index >= frame * 2 && sample !== dry[index]);
        expect(i).toBeGreaterThanOrEqual(frame * 2);
        expect(i).toBeLessThan((frame + 16) * 2);
        for (const block of [0, 1, 7, 15]) {
          const sample = i + block * 16 * 2;
          const gate = Math.min(1, ((block + 1) * 16) / (48000 * 0.005));
          expect(ramp[sample]! - dry[sample]!).toBeCloseTo(
            (full[sample]! - dry[sample]!) * gate,
            12,
          );
        }
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );
  it.runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'replays Send curve edits and release without a routing topology change',
    () => {
      const { data, lead, room, addSend } = makeLiveRoutingFixture();
      data.getMixer().getSubChannels().push(room);
      const send = addSend(lead, 'Room', 0.75);
      const baseline = data.toDiskCSD();
      const fixedBaseline = (amount: number) => {
        send.setLevel(amount);
        return data.toDiskCSD();
      };
      const initial = fixedBaseline(0.5);
      const changed = fixedBaseline(0.25);
      send.setLevel(0.75);
      const parameter = send.getLevelParameter();
      parameter.setPoints([{ time: 0, value: 0.5 }]);
      parameter.setAutomationEnabled(true);
      const changedMixer = data.getMixer().deepCopy('history');
      changedMixer
        .getChannels()[0]!
        .getSends()[0]!
        .getLevelParameter()
        .setPoints([{ time: 0, value: 0.25 }]);
      const releasedMixer = changedMixer.deepCopy('history');
      releasedMixer
        .getChannels()[0]!
        .getSends()[0]!
        .getLevelParameter()
        .setAutomationEnabled(false);
      const changedAt = 384;
      const releasedAt = 576;
      const actions = [
        { frame: changedAt, order: 0, mixer: changedMixer },
        { frame: releasedAt, order: 0, mixer: releasedMixer },
      ];
      const directory = mkdtempSync(join(tmpdir(), 'blue-send-curve-'));
      try {
        const first = render(initial, directory, 'initial');
        const second = render(changed, directory, 'changed');
        const last = render(baseline, directory, 'released');
        const captured = render(buildLiveMixerReference(data, actions), directory, 'performed');
        expect(captured).toHaveLength(first.length);
        const changedSample = changedAt * 2;
        const releasedSample = releasedAt * 2;
        const difference = captured.findIndex((sample, index) => {
          const expected = index < changedSample ? first : index < releasedSample ? second : last;
          return sample !== expected[index];
        });
        expect(difference).toBe(-1);
        const late = render(
          buildLiveMixerReference(data, [{ ...actions[0]!, frame: changedAt + 16 }, actions[1]!]),
          directory,
          'late',
        );
        expect(late.findIndex((sample, index) => sample !== captured[index])).toBe(changedSample);
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );
  it.runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'restores a removed dynamic Send at its new gate target',
    () => {
      const { data, room, addSend } = makeLiveRoutingFixture();
      data.getMixer().getSubChannels().push(room);
      const closed = data.getMixer().deepCopy('history');
      addSend(closed.getChannels()[0]!, 'Room', 0.5).setEnabled(false);
      const restored = closed.deepCopy('history');
      restored.getChannels()[0]!.getSends()[0]!.setEnabled(true);
      const frame = 384;
      const attach = { frame, order: 0, mixer: restored };
      const reference = buildLiveMixerReference(data, [attach]);
      const undo = buildLiveMixerReference(data, [
        { frame: 192, order: 0, mixer: closed },
        { frame: 256, order: 0, mixer: data.getMixer() },
        attach,
      ]);
      const directory = mkdtempSync(join(tmpdir(), 'blue-route-gate-undo-'));
      try {
        const fresh = render(reference, directory, 'new');
        const reverted = render(undo, directory, 'undo');
        expect(reverted).toHaveLength(fresh.length);
        expect(reverted.findIndex((sample, index) => sample !== fresh[index])).toBe(-1);
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );
  it.runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'renders an added return and independent Sends at the accepted block in one stock CSD',
    () => {
      expect(supportsReference).toBe(true);
      const { data, lead, steady, room, roomEffect, addSend } = makeLiveRoutingFixture();
      roomEffect.setCode('aout1 = ain1 * 0.5\naout2 = ain2 * -0.125');
      room.getPreEffects().push(roomEffect);
      data.getMixer().getSubChannels().push(room);
      addSend(lead, 'Room', 0.25);
      addSend(steady, 'Room', 0.125);
      const edited = data.getMixer().deepCopy('history');
      data.getMixer().getSubChannels().length = 0;
      lead.getPostEffects().length = 0;
      steady.getPostEffects().length = 0;
      const frame = 384;
      const performed = buildLiveMixerReference(data, [{ frame, order: 0, mixer: edited }]);
      const directory = mkdtempSync(join(tmpdir(), 'blue-route-reference-'));
      try {
        const dry = render(data.toDiskCSD(), directory, 'dry');
        const mixed = render(performed, directory, 'performed');
        expect(mixed).toHaveLength(dry.length);
        expect(mixed.slice(0, frame * 2)).toEqual(dry.slice(0, frame * 2));
        expect(mixed.slice(frame * 2, (frame + 16) * 2)).not.toEqual(
          dry.slice(frame * 2, (frame + 16) * 2),
        );
        expect(performed.match(/^aRefWet1, aRefWet2 BlueReferenceEffect0 /gm)).toHaveLength(1);
        expect(performed).not.toContain('blueMixerRoute');
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );
  it.runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'preserves Csound macro names while privatizing a dependency of the same name',
    () => {
      expect(supportsReference).toBe(true);
      const { data, shape } = makeLiveMixerFixture();
      data.getGlobalOrcSco().setGlobalOrc('#define FixtureShade #0.5#');
      const dependency = new OpcodeDefinition();
      dependency.setName('FixtureShade');
      dependency.setInTypes('a');
      dependency.setOutTypes('a');
      dependency.setCode(
        [
          'aInput xin',
          '#define FIXTURE_SHAPE(FixtureShade) #($FixtureShade * 0.5)#',
          '#ifdef FixtureShade',
          'aWet = $FIXTURE_SHAPE(aInput) * $FixtureShade',
          '#else',
          'aWet = 0',
          '#endif',
          '#undef FIXTURE_SHAPE',
          'xout aWet',
        ].join('\n'),
      );
      shape.getOpcodeList().addOpcode(dependency);
      shape.setCode(
        [
          '#define FIXTURE_APPLY(SIGNAL) #FixtureShade($SIGNAL)#',
          'aout1 = $FIXTURE_APPLY(ain1)',
          '#undef FIXTURE_APPLY',
          'aout2 FixtureShade ain2',
        ].join('\n'),
      );

      const performed = buildLiveMixerReference(data, [
        { frame: 384, order: 0, mixer: data.getMixer() },
      ]);
      const directory = mkdtempSync(join(tmpdir(), 'blue-mixer-macro-'));
      try {
        const flat = render(data.toDiskCSD(), directory, 'flat');
        const interactive = render(performed, directory, 'performed');
        expect(flat.some((sample) => sample !== 0)).toBe(true);
        const firstDifference = flat.findIndex((sample, index) => sample !== interactive[index]);
        expect(interactive.length).toBe(flat.length);
        expect(firstDifference).toBe(-1);

        shape.setCode(shape.getCode().replace('FixtureShade ain2', 'FixtureShdae ain2'));
        const typo = join(directory, 'misspelled.csd');
        writeFileSync(
          typo,
          buildLiveMixerReference(data, [{ frame: 384, order: 0, mixer: data.getMixer() }]),
        );
        const syntax = spawnSync('csound', ['-d', '-m0', '--syntax-check-only', typo], {
          cwd: directory,
          encoding: 'utf8',
        });
        expect(syntax.status).not.toBe(0);
        expect(syntax.stdout + syntax.stderr).toContain(
          'unable to find opcode with name: FixtureShdae',
        );
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it.runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'adopts known order at the boundary and initializes an initially absent effect when it enters',
    () => {
      expect(supportsReference).toBe(true);
      const { data, channel, shape } = makeLiveMixerFixture();
      channel.getPreEffects().pop();
      const authored = data.deepCopy('history');
      const chain = authored.getMixer().getChannels()[0]!.getPreEffects();
      chain.unshift(shape.deepCopy('history') as Effect);
      const frame = 384;
      const csd = buildLiveMixerReference(data, [{ frame, order: 0, mixer: authored.getMixer() }]);
      expect(csd).not.toContain('opcoderef');
      expect(csd).toContain('reinit ReferenceInitialize');
      const directory = mkdtempSync(join(tmpdir(), 'blue-mixer-reference-'));
      try {
        const direct = render(data.toDiskCSD(), directory, 'direct');
        const changed = render(csd, directory, 'performed');
        expect(changed.length).toBe(direct.length);
        const firstDifference = changed.findIndex((sample, index) => sample !== direct[index]);
        expect(Math.floor(firstDifference / 2)).toBe(frame + 1);
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it.runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'returns to the authored mono panner after removing a stereo effect',
    () => {
      expect(supportsReference).toBe(true);
      const directory = mkdtempSync(join(tmpdir(), 'blue-mixer-mono-'));
      try {
        const fileName = 'source pulse.wav';
        const { data, channel, bytes, manifest, frame, expiry } =
          makeLiveMixerMonoFixture(fileName);
        writeFileSync(join(directory, fileName), bytes);
        const stereoEffect = new Effect();
        stereoEffect.setCode('aout1 = ain1\naout2 = -ain2');
        const removed = data.deepCopy('history');
        channel.getPreEffects().push(stereoEffect);
        const ref = buildLiveMixerReference(
          data,
          [{ frame, order: 0, mixer: removed.getMixer() }],
          manifest,
        );
        const samples = render(ref, directory, 'mono-panner-after-removal');
        const monoRatio = samples[expiry * 2 + 1]! / samples[expiry * 2]!;
        expect(monoRatio).toBeCloseTo(Math.tan(Math.PI / 8), 14);
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it.runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'freezes a removed effect’s file selector during its fade and reads the current value on Undo',
    () => {
      expect(supportsReference).toBe(true);
      const { data, echo } = makeLiveMixerFixture();
      const selector = new BSBFileSelector();
      selector.objectName = 'file';
      selector.setPresetValue('Take A.wav');
      echo.getGraphicInterface().rootGroup.addChild(selector);
      echo.setCode(
        'kChoice strcmpk <file>, "Take B.wav"\n' +
          'kFileGain = kChoice == 0 ? 0.625 : 0.125\n' +
          echo.getCode().replace('aout1 = ain1 + aTap1', 'aout1 = (ain1 + aTap1) * kFileGain'),
      );
      const detached = data.deepCopy('history');
      detached.getMixer().getChannels()[0]!.getPreEffects().shift();
      const restored = data.deepCopy('history');
      const copiedEcho = restored.getMixer().getChannels()[0]!.getPreEffects()[0] as Effect;
      const copiedSelector = copiedEcho
        .getGraphicInterface()
        .rootGroup.getChildren()[0] as BSBFileSelector;
      copiedSelector.setPresetValue('Take B.wav');
      const removed = { frame: 384, order: 0, mixer: detached.getMixer() };
      const reattach = { frame: 960, order: 0 };
      const correct = buildLiveMixerReference(data, [
        removed,
        { ...reattach, mixer: restored.getMixer() },
      ]);
      const noRefresh = buildLiveMixerReference(data, [
        removed,
        { ...reattach, mixer: data.getMixer() },
      ]);
      const earlyWrite = correct.replace(
        'kRefFrame = (timeinstk() - 1) * ksmps',
        'kRefFrame = (timeinstk() - 1) * ksmps\nif kRefFrame == 512 then\ngSBlueReferenceEffect0_0 strcpyk "Take B.wav"\nendif',
      );
      const directory = mkdtempSync(join(tmpdir(), 'blue-mixer-held-file-'));
      try {
        const actual = render(correct, directory, 'held');
        const stale = render(noRefresh, directory, 'unchanged-path');
        const leaked = render(earlyWrite, directory, 'early-write');
        expect(actual.length).toBe(stale.length);
        expect(Math.floor(actual.findIndex((sample, index) => sample !== stale[index]) / 2)).toBe(
          reattach.frame + 1,
        );
        const firstLeak = Math.floor(
          actual.findIndex((sample, index) => sample !== leaked[index]) / 2,
        );
        expect(firstLeak).toBeGreaterThanOrEqual(512);
        expect(firstLeak).toBeLessThan(reattach.frame);
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it('retains direct state across bypass and re-enable while scheduling owner controls', () => {
    const { data, echo } = makeLiveMixerFixture();
    const parameter = new Parameter();
    parameter.setName('mix');
    parameter.setAutomationEnabled(true);
    parameter.setPoints([
      { time: 0, value: 0.5 },
      { time: 0.05, value: 0.875 },
    ]);
    echo.addParameter(parameter);
    echo.setCode(echo.getCode().replace('aout1 =', 'aout1 = <mix> *'));
    const bypassed = data.deepCopy('history');
    (bypassed.getMixer().getChannels()[0]!.getPreEffects()[0] as Effect).setEnabled(false);
    const csd = buildLiveMixerReference(data, [
      { frame: 384, order: 0, mixer: bypassed.getMixer() },
      { frame: 960, order: 0, mixer: data.getMixer() },
    ]);
    expect(csd.match(/aRefWet1, aRefWet2 BlueReferenceEffect0 /g)).toHaveLength(1);
    expect(csd).toContain('aRefGain BlueReferenceFadeOut');
    expect(csd).toContain('gkBlueReferenceEffect0_0 = gkBlueReferenceDesired0');
    expect(csd).toContain('giBlueReferenceLane0_0 ftgen');
    expect(data.toDiskCSD()).toContain('Param: mix');
  });

  it.runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'retains small opposite-lane contributions in ordinary and performed disk renders',
    () => {
      const { data, master } = makeLiveRoutingFixture();
      const mixer = data.getMixer();
      mixer.setPanningEnabled(true);
      mixer.setPanLawDb(-3);
      mixer.setPanOffCenterBoost(false);
      const directory = mkdtempSync(join(tmpdir(), 'blue-pan-width-'));
      try {
        const dry = render(data.toDiskCSD(), directory, 'balance');
        master.setStereoPanMode('stereoPan');
        master.setPanWidth(0.9999);
        const position = 0.5 - master.getPanWidth() * 0.5;
        const angle = (position * Math.PI) / 2;
        const i = 384 * 2;
        const expected = dry[i]! * Math.sin(angle) + dry[i + 1]! * Math.cos(angle);
        expect(Math.abs(expected - dry[i + 1]!)).toBeGreaterThan(1e-7);
        const ordinary = render(data.toDiskCSD(), directory, 'ordinary');
        const performed = render(buildLiveMixerReference(data, []), directory, 'performed');
        expect(ordinary[i + 1]).toBeCloseTo(expected, 13);
        expect(performed[i + 1]).toBe(ordinary[i + 1]);
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it('uses accepted manual pan and gain on the existing strips', () => {
    const { data, lead } = makeLiveRoutingFixture();
    data.getMixer().setPanningEnabled(true);
    const edited = data.historyCopy().getMixer();
    const moved = edited
      .getChannels()
      .find((strip) => strip.getRuntimeIdentity() === lead.getRuntimeIdentity())!;
    moved.setPan(0);
    moved.setLevel(-Infinity);
    const csd = buildLiveMixerReference(data, [{ frame: 384, order: 0, mixer: edited }]);
    expect(csd).toMatch(/aRefBus0_1 \*= 0\b/);
    expect(csd).toContain('kRefLevel = -10000');
    expect(csd).not.toMatch(/-Infinity|-∞/);
  });

  it('marks only the move and return removal boundaries for topology smoothing', () => {
    const { data } = makeLiveMixerFixture();
    const bypassed = data.getMixer().deepCopy('history');
    const chain = bypassed.getChannels()[0]!.getPreEffects();
    (chain[0] as Effect).setEnabled(false);
    const reordered = bypassed.deepCopy('history');
    const reorderedChain = reordered.getChannels()[0]!.getPreEffects();
    const moved = reorderedChain.pop()!;
    reorderedChain.unshift(moved);
    const removedReturn = reordered.deepCopy('history');
    removedReturn.getChannels()[0]!.getSends()[0]!.setSendChannel('Master');
    removedReturn.getSubChannels().length = 0;
    const csd = buildLiveMixerReference(data, [
      { frame: 384, order: 0, mixer: bypassed },
      { frame: 576, order: 0, mixer: reordered },
      { frame: 768, order: 0, mixer: removedReturn },
    ]);
    expect(csd).toContain('kBlueSmoothTopology = (kRefFrame == 576 || kRefFrame == 768) ? 1 : 0');
  });

  it('keeps a processor bypassed when an edit also moves it and removes its former strip', () => {
    const { data } = makeLiveMixerFixture();
    const bypassed = data.getMixer().deepCopy('history');
    const moved = bypassed.getSubChannels()[0]!.getPreEffects()[0] as Effect;
    moved.setEnabled(false);
    bypassed.getMaster().getPreEffects().push(moved);
    bypassed.getChannels()[0]!.getSends()[0]!.setSendChannel('Master');
    bypassed.getSubChannels().length = 0;
    const enabled = bypassed.deepCopy('history');
    (enabled.getMaster().getPreEffects()[0] as Effect).setEnabled(true);

    const performed = buildLiveMixerReference(data, [
      { frame: 384, order: 0, mixer: bypassed },
      { frame: 560, order: 0, mixer: enabled },
    ]);
    const processorCalls = (csd: string) =>
      csd.match(/aRefWet1, aRefWet2 BlueReferenceEffect\d+ /g);
    expect(processorCalls(performed)).toEqual(processorCalls(buildLiveMixerReference(data, [])));
    expect(performed).toContain('aRefGain BlueReferenceFadeIn kRefFrame + aRefSample, 560, 0');
  });

  it.runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'crossfades through dry audio in 10 ms, pauses bypassed DSP, and initializes fresh DSP on Undo',
    () => {
      const { data, channel, master } = makeLiveMixerFixture();
      const voice = data.getArrangement().getArrangement()[0]!.instr as GenericInstrument;
      voice.setText('aSignal init 0.25\nblueMixerOut aSignal, aSignal');
      data.getGlobalOrcSco().setGlobalSco('i 1 0 0.06');
      master.getPostEffects().length = 0;
      data.getMixer().getSubChannels().length = 0;
      channel.setLevel(0);
      const effect = new Effect();
      effect.setCode(
        'kCount init 0\nkCount += 1\naout1 = ain1 * kCount * 0.005\naout2 = ain2 * kCount * 0.005',
      );
      channel.getPreEffects().splice(0, channel.getPreEffects().length, effect);
      const bypassed = data.getMixer().deepCopy('history');
      (bypassed.getChannels()[0]!.getPreEffects()[0] as Effect).setEnabled(false);
      const removed = data.getMixer().deepCopy('history');
      removed.getChannels()[0]!.getPreEffects().length = 0;
      const offFrame = 384;
      const fadeFrames = 480;
      const onFrame = 1376;
      const applied = (mixer: typeof removed) =>
        buildLiveMixerReference(data, [
          { frame: offFrame, order: 0, mixer },
          { frame: onFrame, order: 0, mixer: data.getMixer() },
        ]);
      const directory = mkdtempSync(join(tmpdir(), 'blue-mixer-crossfade-'));
      try {
        const full = render(buildLiveMixerReference(data, []), directory, 'full');
        const paused = render(applied(bypassed), directory, 'bypassed');
        const fresh = render(applied(removed), directory, 'removed');
        for (const rendered of [paused, fresh]) {
          expect(rendered[offFrame * 2]).toBe(full[offFrame * 2]);
          expect(rendered[(offFrame + fadeFrames - 1) * 2]).toBe(0.25);
          expect(rendered[(onFrame - 1) * 2]).toBe(0.25);
          expect(rendered[onFrame * 2]).toBe(0.25);
        }
        const midpoint = offFrame + fadeFrames / 2;
        const wetGain = (fadeFrames - 1 - (midpoint - offFrame)) / (fadeFrames - 1);
        expect(paused[midpoint * 2]).toBeCloseTo(0.25 + (full[midpoint * 2]! - 0.25) * wetGain, 14);
        const after = (onFrame + fadeFrames) * 2;
        const pausedFrames = onFrame - (offFrame + fadeFrames);
        expect(paused[after]).toBe(full[after - pausedFrames * 2]);
        expect(fresh[after]).toBe(full[after - onFrame * 2]);
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it.runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'performs no-edit numeric automation on the current block with projected tempo and duplicate points',
    () => {
      expect(supportsReference).toBe(true);
      const { data, channel, steady, returned, master } = makeLiveMixerFixture();
      channel.getPreEffects().length = 0;
      steady.getPostEffects().length = 0;
      returned.getPreEffects().length = 0;
      master.getPostEffects().length = 0;
      const source = data.getArrangement().getArrangement()[0]!.instr as GenericInstrument;
      source.setText('aLeft = 0.125\naRight = -0.25\nblueMixerOut aLeft, aRight');
      data.getGlobalOrcSco().setGlobalSco('i 1 0 0.016');
      const tempo = data.getScore().getTimeContext().getTempoMap();
      tempo.setTempo(120);
      tempo.setEnabled(true);
      const peakSeconds = (4 * 16) / 48000;
      const wet = new Parameter();
      wet.setName('wet');
      wet.setAutomationEnabled(true);
      wet.setPoints([
        { time: 0, value: 0.15 },
        { time: peakSeconds * 2, value: 0.4 },
        { time: peakSeconds * 2, value: 0.73 },
        { time: peakSeconds * 4, value: 0.22 },
      ]);
      const gain = new Effect();
      gain.setCode('aout1 = ain1 * <wet>\naout2 = ain2 * <wet>');
      gain.addParameter(wet);
      master.getPostEffects().push(gain);

      const current = buildLiveMixerReference(data, []);
      const late = current.replace(
        'kRefAutomationBlock = kRefFrame / ksmps',
        'kRefAutomationBlock = max(0, kRefFrame / ksmps - 1)',
      );
      const directory = mkdtempSync(join(tmpdir(), 'blue-mixer-block-automation-'));
      try {
        const actual = render(current, directory, 'current');
        const shifted = render(late, directory, 'late');
        for (let frame = 0; frame < 12 * 16; frame++) {
          const time = (Math.floor(frame / 16) * 16) / 48000;
          const wetAtBlock =
            time < peakSeconds
              ? ((0.4 - 0.15) / peakSeconds) * time + 0.15
              : time < 2 * peakSeconds
                ? ((0.22 - 0.73) / peakSeconds) * (time - peakSeconds) + 0.73
                : 0.22;
          expect(actual[frame * 2]).toBe(0.125 * wetAtBlock);
          expect(actual[frame * 2 + 1]).toBe(-0.25 * wetAtBlock);
        }
        expect(actual.findIndex((sample, index) => sample !== shifted[index]) / 2).toBe(16);
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it('accepts direct mixer operations and additional source controls in one warm timeline', () => {
    const { data, bassTrackId } = createSharedPlaybackProject();
    const effect = new Effect();
    effect.setCode('aout1 = ain1 * 0.5\naout2 = ain2 * 0.5');
    const authored = data.deepCopy('history');
    authored.getMixer().getMaster().getPostEffects().push(effect);
    const { csdText } = buildSharedPlaybackReference(
      data,
      {
        initialBeat: data.getRenderStartTime(),
        scoreParticipating: true,
        endFrame: 48000,
        actions: [
          { kind: 'mixer', frame: 384, order: 0, mixer: authored.getMixer() },
          {
            kind: 'source',
            frame: 384,
            order: 1,
            changes: [{ trackId: bassTrackId, source: { kind: 'stopped' } }],
          },
        ],
      },
      undefined,
      64,
    );
    expect(csdText).toContain('kRefFrame >= 448');
    expect(csdText).toContain('reinit ReferenceInitialize');
    expect(csdText).not.toContain('blueMixerProcessCold');
  });
});
