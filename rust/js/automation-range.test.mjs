import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const bindings = '../target/node/blue_data_wasm.js';

function writeSilentWave(path, channels) {
  const frames = 44100;
  const stride = channels * 2;
  const samples = Buffer.alloc(44 + frames * stride);
  samples.write('RIFF', 0);
  samples.writeUInt32LE(samples.length - 8, 4);
  samples.write('WAVEfmt ', 8);
  samples.writeUInt32LE(16, 16);
  samples.writeUInt16LE(1, 20);
  samples.writeUInt16LE(channels, 22);
  samples.writeUInt32LE(frames, 24);
  samples.writeUInt32LE(frames * stride, 28);
  samples.writeUInt16LE(stride, 32);
  samples.writeUInt16LE(16, 34);
  samples.write('data', 36);
  samples.writeUInt32LE(samples.length - 44, 40);
  writeFileSync(path, samples);
}

test(
  'One checked range previews and publishes a mixed Track edit and invalidates compilation',
  {
    skip:
      !existsSync(new URL(bindings, import.meta.url)) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const directory = mkdtempSync(join(tmpdir(), 'blue-joint-range-'));
    t.after(() => rmSync(directory, { recursive: true, force: true }));
    writeSilentWave(join(directory, 'mono.wav'), 1);
    writeSilentWave(join(directory, 'stereo.wav'), 2);
    const project = new BlueProject(createRequire(import.meta.url)(bindings));
    t.after(() => project.close());
    const fixture = new URL('../fixtures/mixer-track-audio-interleaved.blue', import.meta.url);
    assert.ok(project.load(readFileSync(fixture, 'utf8'), 'mixed', 'joint').ok);
    const [mono, stereo] = project.keyedScoreTimeline()[0].layers;
    const { document, parameters } = project.automationSnapshot();
    const { id, owner } = parameters.find((p) => p.track === mono.key && p.name === 'Volume');
    const apply = (op) =>
      project.applyAutomation({
        document,
        revision: project.revision(),
        layer: mono.key,
        op: { owner, id, ...op },
      });
    assert.ok(apply({ type: 'assign', enable: true }));
    assert.ok(apply({ type: 'insertPoint', index: 1, time: 4, value: -3 }));
    const openSession = () => ({
      resolve({ kind, path }) {
        assert.equal(kind, 'audio');
        assert.ok(['mono.wav', 'stereo.wav'].includes(path));
        const file = join(directory, path);
        const header = readFileSync(file);
        return {
          kind,
          path: file,
          channels: header.readUInt16LE(22),
          sampleRate: header.readUInt32LE(24),
          frames: header.readUInt32LE(40) / header.readUInt16LE(32),
        };
      },
      dispose() {},
    });
    const original = project.saveXml();
    const beforeCsd = await project.compile({ disk: true, openSession });
    const revision = project.revision();
    const patch = {
      document,
      revision,
      start: 2.5,
      end: 7,
      rows: [
        { layer: mono.key, lines: [{ owner, id }] },
        { layer: stereo.key, lines: [] },
      ],
      placements: [mono.clips[0].key, mono.objects[0].key],
      transform: { type: 'move', delta: -3 },
    };

    const start = Promise.withResolvers();
    const pending = project.compile({
      disk: true,
      openSession: () => ({
        resolve() {
          start.resolve();
          return new Promise(() => {});
        },
        dispose() {},
      }),
    });
    await start.promise;
    const draft = project.previewAutomationRange(patch);
    assert.deepEqual([draft.start, draft.end], [0.5, 5]);
    assert.deepEqual(
      draft.placements.map(({ startBeat }) => startBeat),
      [0, 2],
    );
    assert.throws(
      () =>
        project.applyAutomationRange({
          ...patch,
          transform: { type: 'scale', edge: 'left', factor: 0.5 },
        }),
      /placement/i,
    );
    assert.equal(project.revision(), revision);
    assert.equal(project.saveXml(), original);
    const rejection = assert.rejects(pending, { name: 'AbortError' });
    assert.ok(project.applyAutomationRange(patch));
    await rejection;
    assert.throws(() => project.previewAutomationRange(patch), /stale/i);
    const [changed] = project.keyedScoreTimeline()[0].layers;
    assert.deepEqual(
      changed.clips.map(({ key, slot }) => [key, slot]),
      mono.clips.map(({ key, slot }) => [key, slot]),
    );
    assert.deepEqual(
      changed.objects.map(({ key }) => key),
      mono.objects.map(({ key }) => key),
    );
    assert.deepEqual(changed.clips[0].durationBeats, 1);
    assert.deepEqual(changed.clips[1], mono.clips[1]);
    const afterCsd = await project.compile({ disk: true, openSession });
    assert.notEqual(afterCsd, beforeCsd);

    const after = project.saveXml();
    assert.ok(project.load(after, 'mixed-reopened', 'joint-reopened').ok);
    assert.equal(await project.compile({ disk: true, openSession }), afterCsd);
    assert.equal(project.saveXml(), after);
  },
);
