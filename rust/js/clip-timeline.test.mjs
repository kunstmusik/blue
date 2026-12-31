import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);

test(
  'keyed clip geometry survives object edits and the legacy timeline keeps object-only slots',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(
      new URL('../fixtures/mixer-track-audio-interleaved.blue', import.meta.url),
      'utf8',
    );
    assert.throws(() => doc.keyedScoreTimeline(), /no project loaded/i);
    assert.ok(doc.load(xml, 'interleaved.blue', 'clips').ok);
    const track = () => doc.keyedScoreTimeline()[0].layers[0];
    const before = track();
    assert.deepEqual(
      before.clips.map(({ name, startBeat, durationBeats, slot }) => ({
        name,
        startBeat,
        durationBeats,
        slot,
      })),
      [
        { name: 'Mono clip', startBeat: 2, durationBeats: 1, slot: 0 },
        { name: 'Second Mono clip', startBeat: 6, durationBeats: 1, slot: 2 },
      ],
    );
    assert.ok(before.clips.every(({ key }) => key.startsWith('clip:')));
    assert.notEqual(before.clips[0].key, before.clips[1].key);
    assert.equal(before.key, doc.editableScoreLayers()[0].id);
    const firstTarget = before.objects[0].target;
    const clipboard = doc.copyScoreSelection([firstTarget]);
    const live = (op) => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision, op };
    };

    assert.equal(doc.applyStructure(live({ type: 'create', layer: before.key, start: 1 })), true);
    assert.equal(doc.applyStructure(live({ type: 'duplicate', target: firstTarget })), true);
    const withCopies = track();
    assert.deepEqual(withCopies.clips, before.clips);
    assert.equal(new Set(withCopies.objects.map(({ key }) => key)).size, 4);

    assert.equal(doc.applyStructure(live({ type: 'delete', target: firstTarget })), true);
    const { objects, clips } = track();
    assert.deepEqual(objects, withCopies.objects.slice(1));
    assert.deepEqual(clips, [before.clips[0], { ...before.clips[1], slot: 1 }]);
    const added = doc.applySelection(
      live({ type: 'paste', clipboard, layer: before.key, start: 3 }),
    );
    assert.equal(added.type, 'added');
    const after = track();
    assert.deepEqual(after.clips, clips);
    assert.deepEqual(after.objects.slice(0, 3), objects);
    assert.equal(after.objects[3].target, added.targets[0]);
    assert.ok(withCopies.objects.every(({ key }) => key !== after.objects[3].key));

    const legacy = doc.scoreTimeline()[0].layers[0];
    assert.equal(legacy.audioClipCount, 2);
    assert.deepEqual(
      legacy.objects.map(({ target }) => target),
      after.objects.map(({ target }) => target),
    );
    assert.equal(legacy.clips, undefined);
    const snapshot = track();
    snapshot.clips[0].slot = 99;
    assert.equal(track().clips[0].slot, 0);

    const saved = doc.saveXml();
    assert.ok(after.clips.every(({ key }) => !saved.includes(key)));
    assert.ok(doc.load(saved, 'interleaved.blue', 'reopened').ok);
    assert.deepEqual(
      track().clips.map(({ key: _key, ...clip }) => clip),
      clips.map(({ key: _key, ...clip }) => clip),
    );
    assert.notEqual(track().clips[0].key, clips[0].key);
    assert.equal(doc.saveXml(), saved);

    const create = {
      ...live({
        type: 'create',
        name: 'Take',
        path: 'take.wav',
        channels: 1,
        durationSeconds: 1,
        startBeat: 3,
      }),
      target: track().key,
    };
    assert.equal(doc.applyAudioClip(create), true);
    const createdClip = track().clips.at(-1);
    assert.equal(createdClip.startBeat, 3);
    assert.equal(createdClip.durationBeats, 2);
    assert.equal(
      doc.applyAudioClip({ ...live({ type: 'trimRight', endBeat: 4 }), target: createdClip.key }),
      true,
    );
    assert.equal(
      doc.applyAudioClip({ ...live({ type: 'fadeOut', seconds: 0.1 }), target: createdClip.key }),
      true,
    );
    const trimmedClip = track().clips.at(-1);
    assert.equal(trimmedClip.key, createdClip.key);
    assert.equal(trimmedClip.durationBeats, 1);

    const [clip] = track().clips;
    const relink = () => ({
      ...live({ type: 'relink', path: 'media/take.wav', channels: 2, durationSeconds: 4 }),
      target: clip.key,
    });
    const stale = relink();
    assert.equal(doc.applyAudioClip(stale), true);
    assert.throws(() => doc.applyAudioClip(stale), /stale/i);
    assert.equal(doc.applyAudioClip(relink()), false);
    const relinked = doc.saveXml();
    assert.match(relinked, /<audioFile>media\/take\.wav<\/audioFile>/);
    assert.deepEqual(track().clips[0], clip);
    assert.ok(doc.load(relinked, 'interleaved.blue', 'relinked').ok);
    assert.equal(doc.saveXml(), relinked);

    const paths = doc.repairableAudioPaths();
    assert.deepEqual(paths, ['media/take.wav', 'mono.wav', 'take.wav', 'stereo.wav']);
    const { document, revision } = doc.patch(null, {});
    const replace = (originalPath, replacementPath) => ({
      originalPath,
      replacementPath,
      channels: 2,
      durationSeconds: 6,
    });
    const first = replace(paths[0], 'mix/a.wav');
    const second = replace('stereo.wav', 'mix/b.wav');
    const repair = (...replacements) => doc.applyAudioRepair({ document, revision, replacements });
    assert.equal(repair(), false);
    assert.throws(() => repair(first, { ...second, channels: 3 }));
    assert.throws(() => repair(first, { ...second, unknown: true }));
    assert.throws(() => repair(first, first));
    assert.equal(doc.saveXml(), relinked);
    const keys = track().clips.map((clip) => clip.key);
    assert.equal(repair(first, second), true);
    assert.throws(() => repair(first), /stale/i);
    assert.deepEqual(
      track().clips.map((clip) => clip.key),
      keys,
    );
    const repaired = doc.saveXml();
    assert.ok(doc.load(repaired, 'interleaved.blue', 'repaired').ok);
    assert.deepEqual(doc.repairableAudioPaths(), [
      'mix/a.wav',
      'mono.wav',
      'take.wav',
      'mix/b.wav',
    ]);
    assert.equal(doc.saveXml(), repaired);
  },
);

test(
  'AudioClip fit and speed operations preserve the selected source in canonical XML',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(
      new URL('../fixtures/mixer-track-audio-interleaved.blue', import.meta.url),
      'utf8',
    ).replace(
      '<numChannels>1</numChannels>',
      '<numChannels>1</numChannels><fileStart>0.25</fileStart><audioTiming version="1" mode="original" endSeconds="0.75"/>',
    );
    assert.ok(doc.load(xml, 'stretch.blue', 'stretch').ok);
    const clip = () => doc.keyedScoreTimeline()[0].layers[0].clips[0];
    const original = doc.saveXml();
    const target = clip().key;
    const edit = (op) => {
      const { document, revision } = doc.patch(null, {});
      return doc.applyAudioClip({ document, revision, target, op });
    };

    assert.throws(() => edit({ type: 'setSpeedMode', mode: 'tape' }));
    assert.throws(() => edit({ type: 'fitToBeats', beats: 0 }), /positive beat duration/);
    assert.equal(doc.saveXml(), original);
    assert.equal(edit({ type: 'fitToBeats', beats: 4 }), true);
    assert.equal(clip().durationBeats, 4);
    assert.equal(clip().key, target);
    assert.match(doc.saveXml(), /mode="sync" endSeconds="0.75" sourceBpm="480"/);
    const fitted = doc.saveXml();
    assert.throws(() => edit({ type: 'setSpeedMode', mode: { repitch: null } }));
    assert.equal(doc.saveXml(), fitted);
    assert.equal(edit({ type: 'setSpeedMode', mode: 'repitch' }), true);
    assert.equal(edit({ type: 'setSpeedMode', mode: 'repitch' }), false);
    const saved = doc.saveXml();
    assert.match(saved, /<fileStart>0.25<\/fileStart>/);
    assert.match(saved, /mode="repitch" endSeconds="0.75" sourceBpm="480"/);
    assert.ok(doc.load(saved, 'stretch.blue', 'reopened').ok);
    assert.equal(clip().durationBeats, 4);
    assert.equal(doc.saveXml(), saved);

    const destination = () => doc.keyedScoreTimeline()[0].layers[1];
    const apply = (op) => {
      const { document, revision } = doc.patch(null, {});
      return doc.applyAudioClip({ document, revision, target: clip().key, op });
    };
    const key = clip().key;
    const before = doc.patch(null, {}).revision;
    for (const endSeconds of [NaN, Infinity, -Infinity]) {
      assert.throws(
        () => apply({ type: 'setSourceRange', startSeconds: 0.375, endSeconds }),
        /finite numbers/,
      );
    }
    for (const range of [{}, { endSeconds: null }]) {
      assert.equal(apply({ type: 'setSourceRange', startSeconds: 0.25, ...range }), false);
    }
    assert.equal(doc.patch(null, {}).revision, before);
    assert.throws(() => apply({ type: 'setBpm', bpm: 0 }));
    assert.throws(() => apply({ type: 'setSourceRange', startSeconds: 1, endSeconds: 0 }));
    assert.throws(() => apply({ type: 'setDuration', seconds: 0.125 }));
    assert.throws(() => apply({ type: 'moveToTrack', layer: key, startBeat: 1 }));
    assert.equal(doc.saveXml(), saved);
    assert.equal(apply({ type: 'setBpm', bpm: 120 }), true);
    assert.equal(clip().durationBeats, 1);
    assert.equal(apply({ type: 'setSourceRange', startSeconds: 0.375, endSeconds: 0.625 }), true);
    assert.equal(clip().durationBeats, 0.5);
    assert.equal(apply({ type: 'setSpeedMode', mode: 'original' }), true);
    assert.equal(apply({ type: 'setDuration', seconds: 0.125 }), true);
    assert.equal(clip().durationBeats, 0.25);
    assert.equal(apply({ type: 'moveToTrack', layer: destination().key, startBeat: 8 }), true);
    const moved = destination().clips.find((c) => c.key === key);
    assert.equal(moved.startBeat, 8);
    assert.equal(moved.durationBeats, 0.25);
    const canonical = doc.saveXml();
    assert.ok(doc.load(canonical, 'stretch.blue', 'moved').ok);
    assert.equal(doc.saveXml(), canonical);
    assert.equal(destination().clips.length, 2);
  },
);
