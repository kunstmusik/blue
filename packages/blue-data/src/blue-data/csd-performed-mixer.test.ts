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

const stock = spawnSync('csound', ['--version'], { encoding: 'utf8' });
const supportsReference =
  stock.status === 0 && /Csound version 7\.0 \(double samples\)/.test(stock.stdout + stock.stderr);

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
        expect(Math.floor(firstDifference / 2)).toBe(frame);
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it.runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'uses the authored mono panner at the first block after the stereo tail expires',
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
        const samples = render(ref, directory, 'mono-tail-expiry');
        const tailRatio = samples[(expiry - 16) * 2 + 1]! / samples[(expiry - 16) * 2]!;
        const monoRatio = samples[expiry * 2 + 1]! / samples[expiry * 2]!;
        expect(tailRatio).toBeCloseTo(0.5, 14);
        expect(monoRatio).toBeCloseTo(Math.tan(Math.PI / 8), 14);
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it.runIf(supportsReference || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
    'holds a detached file selector during its tail and reads the current value on Undo',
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
          reattach.frame,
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

  it('retains direct state across removal and restoration while scheduling owner controls', () => {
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
    const removed = data.deepCopy('history');
    removed.getMixer().getChannels()[0]!.getPreEffects().shift();
    const csd = buildLiveMixerReference(data, [
      { frame: 384, order: 0, mixer: removed.getMixer() },
      { frame: 960, order: 0, mixer: data.getMixer() },
    ]);
    expect(csd.match(/aRefWet1, aRefWet2 BlueReferenceEffect0 /g)).toHaveLength(1);
    expect(csd).toContain('aRefIn1 = 0');
    expect(csd).toContain('aRefGain BlueReferenceFadeOut');
    expect(csd).toContain('gkBlueReferenceEffect0_0 = gkBlueReferenceDesired0');
    expect(csd).toContain('giBlueReferenceLane0_0 ftgen');
    expect(data.toDiskCSD()).toContain('Param: mix');
  });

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
