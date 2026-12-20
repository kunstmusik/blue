import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const meterOption = '{"emitMetering":true}';

test('wrapper validates meter options before acquiring a host and retains the legacy result', async (t) => {
  class Project {
    toCSD() {
      return 'realtime';
    }
    toDiskCSD() {
      return 'disk';
    }
    free() {}
  }
  const project = new BlueProject({ Project });
  t.after(() => project.close());

  function openSession() {
    assert.fail('Invalid options must fail before opening a host');
  }

  for (const invalid of [null, [], 'true', { emitMetering: null }, { emitMetering: 'true' }]) {
    await assert.rejects(project.compileWithBindings(invalid), TypeError);
  }
  await assert.rejects(project.compileWithBindings({ emitMetering: 1, openSession }), TypeError);
  assert.equal(await project.compile(), 'realtime');
  assert.deepEqual(await project.compileWithBindings(), { csdText: 'realtime' });
  assert.deepEqual(await project.compileWithBindings({ disk: true, emitMetering: true }), {
    csdText: 'disk',
  });
});

test('invalid meter requests cannot take over a running host session', async (t) => {
  const ready = Promise.withResolvers();
  const reply = Promise.withResolvers();
  class Project {
    compileStep(_, replies) {
      return replies === '[]' ? '{"request":{"kind":"text"}}' : '{"csd":"first"}';
    }
    free() {}
  }
  const project = new BlueProject({ Project });
  t.after(() => project.close());
  let disposals = 0;
  const first = project.compileWithBindings({
    openSession: () => ({
      resolve() {
        ready.resolve();
        return reply.promise;
      },
      dispose() {
        disposals++;
      },
    }),
  });
  await ready.promise;
  function openSession() {
    assert.fail('Unexpected host acquisition');
  }
  for (const invalid of [
    { emitMeters: true, openSession },
    { [Symbol('unexpected')]: 0, openSession },
    { disk: 'false', openSession },
    { pythonProcessor: 1, openSession },
    { signal: false, openSession },
    { openSession: null },
    Object.create({ emitMetering: true }),
    new Date(),
  ]) {
    await assert.rejects(project.compileWithBindings(invalid), TypeError);
  }
  assert.equal(disposals, 0);
  reply.resolve({ kind: 'text', text: 'valid' });
  assert.deepEqual(await first, { csdText: 'first' });
  assert.equal(disposals, 1);
});

test('a layout getter closing the project cannot leave a freed compiler in use', async () => {
  class Project {
    free() {}
    compileStep() {
      assert.fail('Cannot compile after close');
    }
  }
  const project = new BlueProject({ Project });
  await assert.rejects(
    project.compileWithBindings({
      audioLayout: {
        get 'song.wav'() {
          project.close();
          return 1;
        },
      },
      openSession() {
        assert.fail('Cannot acquire after close');
      },
    }),
    /closed/i,
  );
});

test(
  'generated WASM adds meter bindings only on request and only to realtime profiles',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const raw = new bindings.Project();
    const project = new BlueProject(bindings);
    t.after(() => {
      raw.free();
      project.close();
    });
    const xml = readFileSync(
      new URL('../crates/blue-data/tests/mixer-insert-study.blue', import.meta.url),
      'utf8',
    );
    assert.ok(JSON.parse(raw.loadXml(xml, 'meters.blue', 'raw')).ok);
    assert.ok(project.load(xml, 'meters.blue', 'wrapper').ok);
    const original = raw.saveXml();

    assert.deepEqual(JSON.parse(raw.toRealtimeCSD()), { csdText: raw.toCSD() });
    assert.deepEqual(JSON.parse(raw.compileStep(false, '[]')), { csd: raw.toCSD() });
    for (const compile of [raw.toRealtimeCSD, raw.toRealtimePlaybackCSD, raw.toBlueLiveCSD]) {
      const unmetered = JSON.parse(compile.call(raw));
      assert.equal(Object.hasOwn(unmetered, 'meterBindingMap'), false);
      assert.doesNotMatch(unmetered.csdText, /bm_meter_/);
      assert.deepEqual(JSON.parse(compile.call(raw, '{}')), unmetered);
      assert.deepEqual(JSON.parse(compile.call(raw, '{"emitMetering":false}')), unmetered);
      const { csdText, meterBindingMap, ...bindings } = JSON.parse(compile.call(raw, meterOption));
      assert.equal(meterBindingMap.nchnls, 2);
      assert.deepEqual(
        meterBindingMap.entries.map(({ kind, displayName, channelIndex }) => [
          kind,
          displayName,
          channelIndex,
        ]),
        [
          ['source', '1', 0],
          ['sub', 'Bus', 0],
          ['master', 'Master', undefined],
        ],
      );
      const master = meterBindingMap.entries[2];
      assert.deepEqual(master, { kind: 'master', displayName: 'Master', csdKey: 'sub_Master' });
      for (const { csdKey } of meterBindingMap.entries) {
        for (const metric of ['peak', 'rms']) {
          for (let lane = 0; lane < meterBindingMap.nchnls; lane++) {
            assert.ok(csdText.includes(`"bm_meter_${metric}_${csdKey}_${lane}"`));
          }
        }
      }
      const { csdText: _, ...existingBindings } = unmetered;
      assert.deepEqual(bindings, existingBindings);
      for (const invalid of [
        'null',
        '[]',
        '[true]',
        'true',
        '{"emitMetering":null}',
        '{"emitMetering":"true"}',
        '{"emitMetering":true,"emitMetering":false}',
        '{"unknown":true}',
      ]) {
        assert.throws(() => compile.call(raw, invalid));
        assert.throws(() => raw.compileStep(true, '[]', undefined, undefined, invalid));
      }
    }
    assert.equal(raw.saveXml(), original);
    assert.equal(raw.revision(), 0);

    const realtime = JSON.parse(raw.toRealtimeCSD(meterOption));
    assert.deepEqual(await project.compileWithBindings({ emitMetering: true }), realtime);
    assert.deepEqual(JSON.parse(raw.compileStep(true, '[]', undefined, undefined, meterOption)), {
      csd: raw.toDiskCSD(),
    });

    const disabled = xml
      .replace('<mixer>\n    <enabled>true</enabled>', '<mixer><enabled>false</enabled>')
      .replace('blueMixerOut aTone, aTone', 'outs aTone, aTone');
    assert.ok(JSON.parse(raw.loadXml(disabled, 'disabled.blue', 'disabled')).ok);
    assert.deepEqual(JSON.parse(raw.toRealtimeCSD(meterOption)), { csdText: raw.toCSD() });
  },
);

test(
  'host replay resolves each request once and returns the same standalone compilation and map',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    const xml = readFileSync(
      new URL('../crates/blue-data/tests/mixer-insert-study.blue', import.meta.url),
      'utf8',
    );
    assert.ok(project.load(xml, 'plain.blue', 'plain').ok);
    const baseline = await project.compileWithBindings({ emitMetering: true });
    const scripted = xml
      .replace('blue.soundObject.GenericScore"', 'blue.soundObject.JavaScriptObject"')
      .replace('<score>i1 0 0.5</score>', '<javaScriptCode>return "i1 0 0.5";</javaScriptCode>');
    assert.ok(project.load(scripted, 'scripted.blue', 'scripted').ok);
    const saved = project.saveXml();
    const log = [];
    const result = await project.compileWithBindings({
      emitMetering: true,
      openSession() {
        log.push('open');
        return {
          resolve(request) {
            assert.equal(request.kind, 'script');
            assert.equal(request.language, 'javascript');
            log.push(request.phase);
            return { kind: 'text', text: 'i1 0 0.5' };
          },
          dispose() {
            log.push('dispose');
          },
        };
      },
    });
    assert.deepEqual(log, ['open', 'score', 'dispose']);
    assert.deepEqual(result, baseline);
    assert.equal(project.saveXml(), saved);
    assert.equal(project.revision(), 0);
  },
);
