import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const fixture = new URL('../fixtures/mixer-insert-study.blue', import.meta.url);

test(
  'mixer wrapper preserves same-name targets and cancels compilation only for committed edits',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const report = doc.load(readFileSync(fixture, 'utf8'), 'mixer.blue', 'mixer');
    assert.ok(report.ok, JSON.stringify(report.diagnostics));

    const master = () => doc.mixerSnapshot().channels.find(({ kind }) => kind === 'master');
    const snapshot = doc.mixerSnapshot();
    assert.equal(snapshot.enabled, true);
    assert.deepEqual(
      snapshot.channels.map(({ kind, name }) => [kind, name]),
      [
        ['source', '1'],
        ['submix', 'Bus'],
        ['master', 'Master'],
      ],
    );
    const [first] = master().pre;
    const [second] = master().post;
    assert.deepEqual([first.name, second.name], ['Gain', 'Gain']);
    assert.notEqual(first.id, second.id);
    snapshot.channels.at(-1).pre.length = 0;
    assert.deepEqual(master().pre, [first]);

    const patch = (op) => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision, op };
    };
    const apply = (op) => doc.applyMixer(patch(op));
    const bypass = { type: 'setEntryEnabled', target: first.id, enabled: false };
    const originalXml = doc.saveXml();
    const originalRevision = doc.revision();
    const originalCsd = await doc.compile();
    const pending = doc.compile();
    assert.equal(apply({ ...bypass, enabled: true }), false);
    assert.throws(() => apply({ ...bypass, target: doc.instrumentTargets()[0].id }), /target/i);
    assert.throws(
      () => apply({ type: 'moveEntry', target: first.id, tap: 'post', index: 2 }),
      /valid position/i,
    );
    assert.equal(doc.revision(), originalRevision);
    assert.equal(doc.saveXml(), originalXml);
    assert.equal(await pending, originalCsd);

    const disabling = patch(bypass);
    const staleCompile = doc.compile();
    assert.equal(doc.applyMixer(disabling), true);
    await assert.rejects(staleCompile, { name: 'AbortError' });
    assert.throws(() => doc.applyMixer(disabling), /stale/i);
    assert.deepEqual(master().pre, [{ ...first, enabled: false }]);
    assert.deepEqual(master().post, [second]);
    assert.notEqual(await doc.compile(), originalCsd);

    const move = { type: 'moveEntry', target: first.id, tap: 'post', index: 1 };
    assert.equal(apply(move), true);
    assert.deepEqual(master().pre, []);
    assert.deepEqual(master().post, [second, { ...first, enabled: false }]);
    assert.equal(apply(move), false);
    assert.equal(apply({ ...move, index: 2 }), false);
    assert.equal(apply({ ...bypass, enabled: true }), true);
    assert.deepEqual(master().post, [second, first]);

    const remove = { type: 'removeEntry', target: second.id };
    assert.equal(apply(remove), true);
    assert.deepEqual(master().post, [first]);
    assert.throws(() => apply(remove), /no longer exists/i);
    const edited = doc.saveXml();
    const csd = await doc.compile();
    const disk = await doc.compile({ disk: true });
    assert.ok(doc.load(edited, 'mixer-saved.blue', 'reopen').ok);
    assert.equal(doc.saveXml(), edited);
    assert.equal(await doc.compile(), csd);
    assert.equal(await doc.compile({ disk: true }), disk);
    assert.deepEqual(
      master().post.map(({ id: _id, ...entry }) => entry),
      [{ kind: first.kind, name: first.name, enabled: first.enabled }],
    );
    assert.notEqual(master().post[0].id, first.id);
    assert.throws(() => doc.applyMixer(disabling), /wrong document/i);
    assert.throws(() => apply(bypass), /target/i);
  },
);

test(
  'mixer wrapper supports channel gates, group rename, extra render time, strict wire checks and empty linked track names',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const base = readFileSync(fixture, 'utf8');
    const linked = base
      .replace(
        '<channelList list="channels">',
        `<channelListGroups>
          <channelList listName="Group A" association="g1">
            <channel association="t1"><name></name></channel>
          </channelList>
          <channelList listName="Group A" association="g2">
            <channel><name/><association>t2</association></channel>
          </channelList>
        </channelListGroups><channelList list="channels">`,
      )
      .replace(
        '  </score>',
        `  <trackLayerGroup name="Group A" uniqueId="g1"><tracks><track name="T1" uniqueId="t1"/></tracks></trackLayerGroup>
        <trackLayerGroup name="Group A" uniqueId="g2"><tracks><track name="T2" uniqueId="t2"/></tracks></trackLayerGroup>
        </score>`,
      )
      .replace(
        '<effectsChain bin="pre"/><effectsChain bin="post"/>',
        '<effectsChain bin="pre"><send><sendChannel>Bus</sendChannel><level>0.5</level><enabled>true</enabled></send></effectsChain><effectsChain bin="post"/>',
      );
    const report = doc.load(linked, 'linked.blue', 'phase57');
    assert.ok(report.ok, JSON.stringify(report.diagnostics));

    const snap = doc.mixerSnapshot();
    const t1 = snap.channels[0];
    const t2 = snap.channels[1];
    const bus = snap.channels.find(({ kind }) => kind === 'submix');
    const master = snap.channels.find(({ kind }) => kind === 'master');
    assert.notEqual(t1.id, t2.id);
    assert.equal(t1.name, '');
    assert.equal(t2.name, '');
    assert.equal(t1.groupAssociation, 'g1');
    assert.equal(t2.groupAssociation, 'g2');
    assert.equal(master.soloAvailable, false);

    const patch = (op) => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision, op };
    };
    const apply = (op) => doc.applyMixer(patch(op));

    // Strict wire rejection for unknown fields, arrays and private inverses.
    const originalXml = doc.saveXml();
    const originalRevision = doc.revision();
    for (const bad of [
      ['setChannelGates', t1.id, true],
      { type: 'setChannelGates', target: t1.id, muted: true, extra: 1 },
      { type: 'setChannelGates', target: t1.id, muted: null, solo: true },
      { type: 'setChannelGates', target: t1.id, muted: true, solo: null },
      { type: 'setChannelGates', target: t1.id, solo: 'true' },
      { type: 'restoreChannelGates', target: t1.id, muted: true },
      { type: 'restoreGroupNames', association: 'g1', mixerName: 'a', scoreName: 'b' },
      { type: 'restoreExtraRenderTime', beats: 1 },
      { type: 'renameGroup', association: 'g1', name: 'X', extra: true },
      { type: 'setExtraRenderTime', beats: 0.5, extra: true },
    ]) {
      assert.throws(() => apply(bad));
    }
    // Master solo atomic rejection.
    assert.throws(
      () => apply({ type: 'setChannelGates', target: master.id, muted: true, solo: false }),
      /master/i,
    );
    assert.equal(doc.mixerSnapshot().channels.find(({ kind }) => kind === 'master').muted, false);

    assert.equal(doc.saveXml(), originalXml);
    assert.equal(doc.revision(), originalRevision);

    // Muted solo return: source send remains included while output is excluded and unreachable.
    assert.equal(apply({ type: 'setChannelGates', target: bus.id, solo: true }), true);
    assert.equal(apply({ type: 'setChannelGates', target: bus.id, muted: true }), true);
    const orch = doc.mixerSnapshot().channels.find(({ name }) => name === '1');
    assert.equal(orch.outputExcludedBySolo, true);
    assert.equal(orch.hasIncludedSend, true);
    assert.equal(orch.reachesAudibleOutput, false);

    const gateEdit = { type: 'setChannelGates', target: bus.id, muted: false, solo: false };
    const staleGate = patch(gateEdit);
    assert.equal(apply({ type: 'setEnabled', enabled: false }), true);
    const bypassedXml = doc.saveXml();
    const bypassedRevision = doc.revision();
    assert.throws(() => doc.applyMixer(staleGate), /stale project revision/i);
    assert.throws(() => apply(gateEdit), /mixer is disabled/i);
    assert.equal(doc.saveXml(), bypassedXml);
    assert.equal(doc.revision(), bypassedRevision);
    const dormant = doc.mixerSnapshot().channels.find(({ id }) => id === bus.id);
    assert.equal(dormant.muted, true);
    assert.equal(dormant.solo, true);
    assert.equal(apply({ type: 'setEnabled', enabled: true }), true);

    // Group rename validation and unique targeting.
    assert.throws(
      () => apply({ type: 'renameGroup', association: 'g1', name: '  ' }),
      /group name/i,
    );
    for (const name of [' null ', '\uFEFF', '\uFEFFnull\uFEFF']) {
      assert.throws(() => apply({ type: 'renameGroup', association: 'g1', name }), /group name/i);
    }
    assert.throws(
      () => apply({ type: 'renameGroup', association: 'missing', name: 'New' }),
      /group/i,
    );
    assert.throws(
      () => apply({ type: 'renameGroup', association: 'g1', name: '\u000bNew' }),
      /group name/i,
    );
    assert.throws(() => apply({ type: 'renameGroup', association: ' g1 ', name: 'New' }), /group/i);
    assert.equal(apply({ type: 'renameGroup', association: 'g1', name: 'Renamed A' }), true);
    assert.equal(doc.mixerSnapshot().channels[0].group, 'Renamed A');
    assert.equal(doc.mixerSnapshot().channels[1].group, 'Group A');

    // Extra render time validation and persistence (unrelated edit preserves empty Track names).
    assert.throws(() => apply({ type: 'setExtraRenderTime', beats: -0.1 }), /extra render time/i);
    assert.throws(() => apply({ type: 'setExtraRenderTime', beats: Number.NaN }), TypeError);
    assert.throws(() => apply({ type: 'setExtraRenderTime', beats: Infinity }), TypeError);
    assert.equal(apply({ type: 'setExtraRenderTime', beats: 0 }), false);
    assert.equal(apply({ type: 'setExtraRenderTime', beats: 0.75 }), true);

    const saved = doc.saveXml();
    assert.ok(!saved.includes('Track 1'));
    assert.ok(doc.load(saved, 'linked-saved.blue', 'phase57-reload').ok);
    const reloaded = doc.mixerSnapshot();
    assert.equal(reloaded.extraRenderTime, 0.75);
    assert.equal(reloaded.channels[0].name, '');
    assert.equal(reloaded.channels[0].association, 't1');
    assert.equal(reloaded.channels[0].group, 'Renamed A');
    assert.notEqual(reloaded.channels[0].id, t1.id);

    // Invalid empty names fail load without replacing the accepted document.
    for (const badXml of [
      linked.replace('<name></name>', ''),
      linked.replace('association="t1"', 'association="missing-track"'),
      base.replace('<name>1</name>', '<name></name>'),
      base.replace('<name>Bus</name>', '<name></name>'),
      base.replace('<name>Master</name>', '<name></name>'),
    ]) {
      const badReport = doc.load(badXml, 'bad.blue', 'phase57-bad');
      assert.equal(badReport.ok, false);
      assert.equal(doc.saveXml(), saved);
    }

    const mismatchedGroup = linked.replace('uniqueId="g1"', 'uniqueId=" g1 "');
    assert.ok(doc.load(mismatchedGroup, 'mismatched-group.blue', 'phase57-mismatch').ok);
    assert.equal(doc.mixerSnapshot().channels[0].groupAssociation, null);
    assert.throws(
      () => apply({ type: 'renameGroup', association: 'g1', name: 'Wrong Group' }),
      /unique linked track layer group/i,
    );
  },
);

test(
  'mixer wrapper applies precise manual levels and protects automated levels',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(fixture, 'utf8').replace(
      '<effectsChain bin="pre"/><effectsChain bin="post"/>',
      `<effectsChain bin="pre"/><effectsChain bin="post"/>
        <parameter name="Volume" uniqueId="automated-volume" label="dB" min="-96" max="12"
                   automationEnabled="true" value="-12" curve="STEP">
          <points><point time="0" value="-12"/><point time="1" value="-6"/></points>
        </parameter>`,
    );
    const report = doc.load(xml, 'levels.blue', 'levels');
    assert.ok(report.ok, JSON.stringify(report.diagnostics));

    const [source, bus, master] = doc.mixerSnapshot().channels;
    assert.deepEqual(
      [source.levelAutomated, bus.levelAutomated, master.levelAutomated],
      [true, false, false],
    );
    const patch = (op) => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision, op };
    };
    const apply = (op) => doc.applyMixer(patch(op));
    const edit = { type: 'setChannelLevel', target: master.id, level: -12.3456789 };
    const originalXml = doc.saveXml();
    const originalRevision = doc.revision();
    const originalCsd = await doc.compile();
    const stillCompiling = doc.compile();

    for (const invalid of [
      ['setChannelLevel', master.id, -12],
      { type: edit.type, target: master.id },
      { ...edit, level: null },
      { ...edit, level: '-12' },
      { ...edit, extra: 1 },
      { type: 'restoreChannelLevel', key: master.id, level: 24.125 },
    ]) {
      assert.throws(() => apply(invalid));
    }
    const { document, revision, op } = patch(edit);
    assert.throws(() => doc.applyMixer([document, revision, op]));
    for (const level of [NaN, Infinity, -Infinity]) {
      assert.throws(() => apply({ ...edit, level }), TypeError);
    }
    for (const level of [-96.01, 12.01]) {
      assert.throws(() => apply({ ...edit, level }), /level.*finite number/i);
    }
    assert.throws(() => apply({ ...edit, target: source.id }), /level.*automation/i);
    assert.throws(() => apply({ ...edit, target: master.pre[0].id }), /target/i);
    assert.equal(apply({ ...edit, level: master.level }), false);
    assert.equal(doc.revision(), originalRevision);
    assert.equal(doc.saveXml(), originalXml);
    assert.equal(await stillCompiling, originalCsd);

    const stale = patch(edit);
    const staleCompilation = doc.compile();
    assert.equal(doc.applyMixer(stale), true);
    await assert.rejects(staleCompilation, { name: 'AbortError' });
    assert.throws(() => doc.applyMixer(stale), /stale/i);
    assert.deepEqual(doc.mixerSnapshot().channels, [source, bus, { ...master, level: edit.level }]);
    const saved = doc.saveXml();
    const changedCsd = await doc.compile();
    assert.notEqual(changedCsd, originalCsd);
    assert.ok(doc.load(saved, 'levels-saved.blue', 'levels-reload').ok);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), changedCsd);

    const [reopenedSource, reopenedBus, reopenedMaster] = doc.mixerSnapshot().channels;
    assert.equal(reopenedSource.levelAutomated, true);
    assert.equal(reopenedMaster.level, edit.level);
    assert.equal(apply({ type: 'setEnabled', enabled: false }), true);
    const bypassedRevision = doc.revision();
    assert.throws(() => apply({ ...edit, target: reopenedSource.id }), /level.*automation/i);
    assert.equal(doc.revision(), bypassedRevision);
    assert.equal(apply({ ...edit, target: reopenedBus.id, level: -96 }), true);
    const bypassed = doc.mixerSnapshot();
    assert.equal(bypassed.enabled, false);
    assert.equal(bypassed.channels[1].level, -96);
    assert.equal(bypassed.channels[1].muted, false);
  },
);

test(
  'mixer wrapper edits panning settings and preserves inactive parameters on reload',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(fixture, 'utf8').replace(
      '<effectsChain bin="pre"/><effectsChain bin="post"/>',
      `<effectsChain bin="pre"/><effectsChain bin="post"/>
        <parameter name="Width" uniqueId="automated-width" automationEnabled="true"
                   value="0.8" curve="STEP">
          <points><point time="0" value="0.8"/><point time="1" value="0.4"/></points>
        </parameter>`,
    );
    const report = doc.load(xml, 'panning.blue', 'panning');
    assert.ok(report.ok, JSON.stringify(report.diagnostics));
    const original = doc.mixerSnapshot();
    const [source, , master] = original.channels;
    assert.equal(original.panningEnabled, false);
    assert.equal(original.panLawDb, -3);
    assert.equal(original.panOffCenterBoost, false);
    assert.deepEqual(source.panAutomated, [false, true, false, false]);
    const patch = (op) => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision, op };
    };
    const apply = (op) => doc.applyMixer(patch(op));
    const mode = (mode) => ({ type: 'setPanMode', target: master.id, mode });
    const pan = (control, value) => ({ type: 'setPanValue', target: master.id, control, value });
    const originalXml = doc.saveXml();
    const revision = doc.revision();
    const originalCsd = await doc.compile();
    const stillCompiling = doc.compile();

    for (const invalid of [
      ['setPanValue', master.id, 'left', 0.25],
      { type: 'setPanningEnabled', enabled: 'true' },
      { type: 'setPanLaw', db: '-3' },
      { type: 'setPanBoost', enabled: true, extra: 1 },
      { type: 'setPanMode', target: master.id },
      mode('monoPan'),
      mode({ dualPan: null }),
      pan('center', 0.5),
      pan({ width: null }, 0.5),
      pan('left', null),
      pan('left', '0.25'),
      { ...pan('left', 0.25), extra: true },
      { ...pan('left', 0.25), type: 'restorePanValue' },
    ]) {
      assert.throws(() => apply(invalid));
    }
    for (const value of [NaN, Infinity, -Infinity]) {
      assert.throws(() => apply(pan('right', value)), TypeError);
      assert.throws(() => apply({ type: 'setPanLaw', db: value }), TypeError);
    }
    assert.throws(() => apply({ type: 'setPanLaw', db: -5 }), /pan law/i);
    for (const value of [-0.01, 1.01]) {
      assert.throws(() => apply(pan('right', value)), /pan value.*finite number/i);
    }
    assert.throws(
      () => apply({ ...pan('width', source.panWidth), target: source.id }),
      /pan control.*automation/i,
    );
    assert.throws(() => apply({ ...mode('dualPan'), target: master.pre[0].id }), /target/i);
    assert.equal(apply(pan('position', master.pan)), false);
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), originalXml);
    assert.deepEqual(doc.mixerSnapshot(), original);
    assert.equal(await stillCompiling, originalCsd);

    const startPanning = patch({ type: 'setPanningEnabled', enabled: true });
    const staleCompilation = doc.compile();
    assert.equal(doc.applyMixer(startPanning), true);
    await assert.rejects(staleCompilation, { name: 'AbortError' });
    assert.throws(() => doc.applyMixer(startPanning), /stale/i);
    for (const db of [0, -6, -3, -4.5]) {
      assert.equal(apply({ type: 'setPanLaw', db }), true);
      assert.equal(doc.mixerSnapshot().panLawDb, db);
    }
    assert.equal(apply({ type: 'setPanBoost', enabled: true }), true);
    assert.equal(apply(mode('stereoPan')), true);
    assert.equal(apply(pan('position', 0.25)), true);
    assert.equal(apply(pan('width', 0.625)), true);
    assert.equal(apply(mode('dualPan')), true);
    assert.equal(apply(pan('left', 0.9)), true);
    assert.equal(apply(pan('right', 0.1)), true);
    assert.equal(apply({ type: 'setPanningEnabled', enabled: false }), true);
    assert.equal(apply(mode('balance')), true);
    assert.equal(apply(mode('stereoPan')), true);
    assert.equal(apply({ type: 'setPanningEnabled', enabled: true }), true);

    const current = doc.mixerSnapshot();
    assert.deepEqual(current, {
      ...original,
      panningEnabled: true,
      panLawDb: -4.5,
      panOffCenterBoost: true,
      channels: [
        source,
        original.channels[1],
        {
          ...master,
          panMode: 'stereoPan',
          pan: 0.25,
          panWidth: 0.625,
          dualPanLeft: 0.9,
          dualPanRight: 0.1,
        },
      ],
    });
    const saved = doc.saveXml();
    assert.match(saved, /uniqueId="automated-width"/);
    const csd = await doc.compile();
    assert.notEqual(csd, originalCsd);
    assert.ok(doc.load(saved, 'panning-saved.blue', 'panning-reload').ok);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), csd);
    assert.deepEqual(doc.mixerSnapshot().channels[0].panAutomated, source.panAutomated);
    assert.throws(() => doc.applyMixer(startPanning), /wrong document/i);
  },
);

test(
  'mixer wrapper validates output choices and preserves route identities across topology edits',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const base = readFileSync(fixture, 'utf8').replace(
      '</channelList>\n    <channel>',
      `
      <channel><name>Monitor</name><outChannel>Master</outChannel>
        <effectsChain bin="post"><send><sendChannel>Bus</sendChannel><level>0</level>
          <enabled>false</enabled></send></effectsChain>
      </channel></channelList>
    <channel>`,
    );
    const load = (xml, prefix) => {
      const report = doc.load(xml, `${prefix}.blue`, prefix);
      assert.ok(report.ok, JSON.stringify(report.diagnostics));
    };
    load(base, 'routing');
    const [source, bus, monitor, master] = doc.mixerSnapshot().channels;
    assert.deepEqual(
      [source.name, bus.name, monitor.name, master.name],
      ['1', 'Bus', 'Monitor', 'Master'],
    );
    const strip = (id) => doc.mixerSnapshot().channels.find((channel) => channel.id === id);
    const { document } = doc.patch(null, {});
    const patch = (op) => ({ document, revision: doc.revision(), op });
    const apply = (op) => doc.applyMixer(patch(op));
    const output = (target, destination) => ({ type: 'setOutput', target, destination });
    const rename = (target, name) => ({ type: 'renameSubchannel', target, name });
    const remove = (target) => ({ type: 'removeSubchannel', target });
    assert.equal(bus.output, 'Master');
    assert.equal(bus.outputTarget, master.id);
    assert.equal(bus.outputIssue, null);
    assert.deepEqual(bus.outputChoices, [
      { id: bus.id, name: 'Bus', issue: 'feedback' },
      { id: monitor.id, name: 'Monitor', issue: 'feedback' },
      { id: master.id, name: 'Master', issue: null },
    ]);
    assert.equal(master.outputTarget, null);
    assert.equal(master.outputIssue, null);
    assert.deepEqual(master.outputChoices, []);

    const unchanged = doc.saveXml();
    const revision = doc.revision();
    const csd = await doc.compile();
    const pending = doc.compile();
    assert.equal(apply(output(bus.id, master.id)), false);
    assert.equal(apply(rename(bus.id, ' Bus ')), false);
    assert.throws(() => apply(output(bus.id, monitor.id)), {
      message: 'This route would create mixer feedback',
    });
    assert.throws(() => apply(output(bus.id, source.id)), {
      message: 'Choose a subchannel or Master as the mixer destination',
    });
    assert.throws(() => apply(output(master.id, bus.id)), /master/i);
    assert.throws(() => apply(output(source.id, 'Bus')), /destination|target/i);
    assert.throws(() => apply(remove(master.id)), {
      message: 'Select a subchannel to rename or remove',
    });
    assert.throws(() => apply(rename(bus.id, 'Monitor')), /name|alias|destination/i);
    for (const invalid of [
      [document, revision, ['addSubchannel']],
      patch(['setOutput', source.id, bus.id]),
      patch({ type: 'addSubchannel', name: 'Arbitrary' }),
      patch({ ...rename(bus.id, 'Room'), extra: true }),
      patch({ ...remove(bus.id), index: 0 }),
      patch({ ...output(source.id, bus.id), destination: null }),
      patch({ type: 'restoreSubchannel', target: bus.id }),
    ])
      assert.throws(() => doc.applyMixer(invalid));
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), unchanged);
    assert.equal(await pending, csd);

    const adding = patch({ type: 'addSubchannel' });
    const staleCompile = doc.compile();
    assert.equal(doc.applyMixer(adding), true);
    await assert.rejects(staleCompile, { name: 'AbortError' });
    assert.throws(() => doc.applyMixer(adding), /stale/i);
    const added = doc.mixerSnapshot().channels[3];
    assert.equal(added.name, 'SubChannel3');
    assert.equal(added.outputTarget, master.id);
    assert.equal(added.level, 0);
    assert.deepEqual([added.pre, added.post], [[], []]);
    assert.equal(apply(output(added.id, bus.id)), true);
    assert.equal(apply(output(source.id, bus.id)), true);
    assert.equal(apply(rename(bus.id, 'Room A')), true);
    assert.equal(strip(bus.id).name, 'Room A');
    for (const id of [source.id, added.id]) {
      assert.equal(strip(id).output, 'Room A');
      assert.equal(strip(id).outputTarget, bus.id);
    }
    assert.equal(strip(monitor.id).post[0].id, monitor.post[0].id);
    assert.equal(strip(monitor.id).post[0].name, 'Room A');
    assert.equal(strip(monitor.id).post[0].send.destination, bus.id);
    assert.equal(apply(remove(bus.id)), true);
    for (const id of [source.id, added.id]) {
      assert.equal(strip(id).output, 'Master');
      assert.equal(strip(id).outputTarget, master.id);
    }
    assert.equal(strip(monitor.id).post[0].id, monitor.post[0].id);
    assert.equal(strip(monitor.id).post[0].name, 'Master');
    assert.equal(strip(monitor.id).post[0].send.destination, master.id);
    assert.equal(apply({ type: 'addSubchannel' }), true);
    const replacement = doc.mixerSnapshot().channels.at(-2);
    assert.equal(apply(rename(replacement.id, 'Room A')), true);
    assert.notEqual(replacement.id, bus.id);
    assert.throws(() => apply(remove(bus.id)), /target|no longer exists/i);
    assert.equal(strip(added.id).outputTarget, master.id);
    const saved = doc.saveXml();
    const disk = await doc.compile({ disk: true });
    load(saved, 'routing-reopen');
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile({ disk: true }), disk);
    assert.equal(strip(replacement.id), undefined);
    assert.throws(() => doc.applyMixer(adding), /wrong document/i);

    const legacy = base
      .replace('<name>Bus</name>', '<name>Room A</name>')
      .replace('<sendChannel>Bus</sendChannel>', '<sendChannel>Room A</sendChannel>')
      .replace('<outChannel>Master</outChannel>', '<outChannel>Room_A</outChannel>');
    load(legacy, 'legacy-output');
    const [legacySource, legacyBus] = doc.mixerSnapshot().channels;
    assert.equal(legacySource.output, 'Room_A');
    assert.equal(legacySource.outputTarget, legacyBus.id);
    assert.equal(legacySource.outputIssue, 'aliasOnly');
    assert.deepEqual(legacySource.outputChoices[0], {
      id: legacyBus.id,
      name: 'Room A',
      issue: null,
    });
    const repair = doc.patch(null, {});
    assert.equal(
      doc.applyMixer({
        document: repair.document,
        revision: repair.revision,
        op: output(legacySource.id, legacyBus.id),
      }),
      true,
    );
    assert.equal(strip(legacySource.id).output, 'Room A');
    assert.equal(strip(legacySource.id).outputIssue, null);
  },
);

test(
  'mixer wrapper authoring and transfer preserve send amount, automation and entry identity',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(fixture, 'utf8').replace(
      '<effectsChain bin="pre"/>',
      `<effectsChain bin="pre"><send>
        <sendChannel>Bus</sendChannel><level>0.27</level>
        <parameter name="Send Amount" uniqueId="original-send" min="0" max="1"
                   value="0.51" bdresolution="-1" automationEnabled="true">
          <line name="" version="2" min="0" max="1" bdresolution="-1"
                color="0" rightBound="false" endPointsLinked="false">
            <linePoint x="0" y="0.83"/><linePoint x="0.5" y="0.43"/>
          </line>
        </parameter>
      </send></effectsChain>`,
    );
    const load = (text, prefix) => {
      const report = doc.load(text, 'sends.blue', prefix);
      assert.ok(report.ok, JSON.stringify(report.diagnostics));
    };
    load(xml, 'sends');
    const [source, bus, master] = doc.mixerSnapshot().channels;
    const original = source.pre[0];
    const strip = (id) => doc.mixerSnapshot().channels.find((channel) => channel.id === id);
    const { document } = doc.patch(null, {});
    const patch = (op) => ({ document, revision: doc.revision(), op });
    const apply = (op) => doc.applyMixer(patch(op));
    const add = (channel, destination) => ({ type: 'addSend', channel, destination, tap: 'post' });
    const move = (target, channel) => ({ type: 'moveSend', target, channel, tap: 'pre' });
    const amount = (target, amount) => ({ type: 'setSendAmount', target, amount });
    const retarget = (target, destination) => ({ type: 'setSendDestination', target, destination });
    const rename = (target, name) => ({ type: 'renameSubchannel', target, name });
    const paste = (send) => ({ type: 'pasteSend', channel: source.id, tap: 'post', send });
    assert.equal(original.send.destination, bus.id);
    assert.equal(original.send.amount, 0.27);
    assert.equal(original.send.amountAutomated, true);
    assert.equal(original.send.parameterId, 'original-send');
    assert.equal(original.send.issue, null);
    assert.equal(source.outputChoices.find(({ id }) => id === bus.id).issue, null);
    assert.ok(!('choices' in original.send));
    assert.deepEqual(doc.mixerSendMoveChoices(original.id), [
      { id: source.id, name: '1', issue: null },
      { id: bus.id, name: 'Bus', issue: 'feedback' },
      { id: master.id, name: 'Master', issue: 'masterCannotRoute' },
    ]);
    const copy = doc.copySend(original.id);
    assert.equal(copy.document, document);
    assert.equal(copy.destination, bus.id);
    assert.match(copy.sendXml, /value="0\.51"/);
    assert.throws(() => doc.copySend(master.pre[0].id), /not a send/i);
    assert.throws(() => doc.mixerSendMoveChoices(master.pre[0].id), /not a send/i);

    const saved = doc.saveXml();
    const revision = doc.revision();
    const pending = doc.compile({ disk: true });
    assert.throws(() => apply(amount(original.id, 0.3)), /under automation/i);
    assert.throws(() => apply(add(master.id, bus.id)), /Master cannot route/i);
    assert.throws(() => apply(add(source.id, source.id)), {
      message: 'Choose a subchannel or Master as the mixer destination',
    });
    assert.throws(() => apply(move(original.id, bus.id)), /feedback/i);
    assert.throws(() => apply(move(original.id, master.id)), /Master cannot route/i);
    for (const bad of [Infinity, NaN, -0.01, 1.01, null, '0.2'])
      assert.throws(() => apply(amount(original.id, bad)));
    for (const invalid of [
      patch(['moveSend', original.id, source.id, 'post']),
      patch({ ...add(source.id, bus.id), amount: 1 }),
      patch({ ...amount(original.id, 0.4), type: 'restoreSendAmount' }),
      patch({ ...retarget(original.id, bus.id), destination: null }),
      patch(paste({ ...copy, version: 2 })),
      patch(paste({ ...copy, history: true })),
      patch(paste(Object.values(copy))),
      patch({ ...paste(copy), after: original.id }),
    ])
      assert.throws(() => doc.applyMixer(invalid));
    assert.equal(await pending, await doc.compile({ disk: true }));
    assert.equal(doc.saveXml(), saved);
    assert.equal(doc.revision(), revision);

    assert.equal(apply(add(source.id, bus.id)), true);
    const manual = strip(source.id).post[0];
    assert.equal(manual.enabled, true);
    assert.equal(manual.send.amount, 1);
    assert.equal(manual.send.amountAutomated, false);
    assert.notEqual(manual.send.parameterId, original.send.parameterId);
    assert.equal(apply(amount(manual.id, 0.123456789)), true);
    assert.equal(strip(source.id).post[0].send.amount, 0.123456789);
    assert.equal(apply(amount(manual.id, 0.123456789)), false);
    assert.equal(apply(amount(manual.id, 0)), true);
    assert.equal(apply(amount(manual.id, 1)), true);
    assert.equal(apply(retarget(manual.id, master.id)), true);
    assert.equal(apply(move(manual.id, bus.id)), true);
    assert.equal(apply(move(manual.id, bus.id)), false);
    assert.equal(strip(bus.id).pre[0].id, manual.id);
    assert.equal(strip(bus.id).pre[0].send.parameterId, manual.send.parameterId);

    assert.equal(apply({ type: 'duplicateSend', target: original.id }), true);
    const duplicate = strip(source.id).pre[1];
    assert.equal(apply(rename(bus.id, 'Wet Return')), true);
    assert.equal(apply(paste(copy)), true);
    const pasted = strip(source.id).post[0];
    const transfers = [duplicate, pasted];
    assert.equal(
      new Set([original.send.parameterId, ...transfers.map((entry) => entry.send.parameterId)])
        .size,
      3,
    );
    assert.equal(new Set([original.id, ...transfers.map((entry) => entry.id)]).size, 3);
    for (const { id, send } of transfers) {
      assert.equal(send.destination, bus.id);
      assert.equal(send.amount, 0.27);
      assert.equal(send.amountAutomated, false);
      const copied = doc.copySend(id);
      assert.match(copied.sendXml, /value="0\.27"/);
      assert.match(copied.sendXml, /x="0\.0" y="0\.83"/);
    }
    assert.equal(
      apply({ type: 'moveSend', target: manual.id, channel: source.id, tap: 'post' }),
      true,
    );
    const moved = strip(source.id).post.at(-1);
    assert.equal(moved.id, manual.id);
    assert.equal(moved.send.parameterId, manual.send.parameterId);
    assert.equal(moved.send.destination, master.id);

    const edited = doc.saveXml();
    const disk = await doc.compile({ disk: true });
    assert.equal(apply({ type: 'removeSubchannel', target: bus.id }), true);
    assert.equal(apply({ type: 'addSubchannel' }), true);
    const replacement = doc.mixerSnapshot().channels.find(({ kind }) => kind === 'submix');
    assert.equal(apply(rename(replacement.id, 'Wet Return')), true);
    const topology = doc.saveXml();
    assert.throws(() => apply(paste(copy)), /mixer channel no longer exists/i);
    assert.equal(doc.saveXml(), topology);

    load(edited, 'sends-reload');
    assert.equal(doc.saveXml(), edited);
    assert.equal(await doc.compile({ disk: true }), disk);
    const reopened = doc.mixerSnapshot().channels[0];
    assert.notEqual(reopened.pre[0].id, original.id);
    assert.equal(reopened.pre[0].send.parameterId, original.send.parameterId);
    assert.equal(reopened.pre[0].send.amountAutomated, true);
    assert.match(doc.copySend(reopened.pre[0].id).sendXml, /value="0\.51"/);
    const reopenedPatch = doc.patch(null, {});
    assert.throws(
      () =>
        doc.applyMixer({
          document: reopenedPatch.document,
          revision: reopenedPatch.revision,
          op: { ...paste(copy), channel: reopened.id },
        }),
      /wrong document/i,
    );

    load(
      xml.replace('<sendChannel>Bus</sendChannel>', '<sendChannel>Missing</sendChannel>'),
      'orphan',
    );
    const orphan = doc.mixerSnapshot().channels[0].pre[0];
    assert.equal(orphan.send.destination, null);
    assert.equal(orphan.send.issue, 'missingDestination');
    assert.throws(() => doc.copySend(orphan.id), /destination no longer exists/i);

    load(xml.replace('<level>0.27</level>', '<level>1.01</level>'), 'out-of-range');
    const invalid = doc.mixerSnapshot().channels[0].pre[0];
    assert.throws(() => doc.copySend(invalid.id), /send amount/i);
    assert.equal(doc.mixerSendMoveChoices(invalid.id)[0].issue, 'invalidSendAmount');
  },
);

test(
  'mixer meter preferences use strict revision-bound edits and preserve default generation',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(fixture, 'utf8');
    assert.ok(doc.load(xml, 'meters.blue', 'meters').ok);
    const patch = (op) => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision, op };
    };
    const apply = (op) => doc.applyMixer(patch(op));
    const { metersEnabled, meterProfile, outputChannels, channels } = doc.mixerSnapshot();
    assert.equal(metersEnabled, false);
    assert.equal(meterProfile, 'peak-rms-linear-plus-6');
    assert.equal(outputChannels, 2);

    const realtime = await doc.compile();
    const disk = await doc.compile({ disk: true });
    const metered = await doc.compileWithBindings({ emitMetering: true });
    assert.equal(metered.meterBindingMap.nchnls, 2);

    const original = doc.saveXml();
    const rev = doc.revision();
    const read = doc.compile();
    assert.equal(apply({ type: 'setMetersEnabled', enabled: false }), false);
    assert.equal(apply({ type: 'setMeterProfile', profile: meterProfile }), false);
    assert.throws(
      () => apply({ type: 'setMeterProfile', profile: 'other' }),
      /supported mixer meter profile/i,
    );
    for (const op of [
      ['setMeterProfile', 'k20-rms-peak'],
      { type: 'setMeterProfile', profile: 'k20-rms-peak', history: true },
      { type: 'restoreMeterProfile', profile: 'k20-rms-peak' },
      { type: 'setMeterProfile', profile: null },
      ['setMetersEnabled', true],
      { type: 'setMetersEnabled', enabled: 'true' },
      { type: 'setMetersEnabled', enabled: true, history: true },
      { type: 'restoreMetersEnabled', enabled: true },
    ])
      assert.throws(() => apply(op));
    assert.equal(doc.saveXml(), original);
    assert.equal(doc.revision(), rev);
    assert.equal(await read, realtime);

    const select = patch({ type: 'setMeterProfile', profile: 'k12-rms-peak' });
    const pending = doc.compile();
    assert.equal(doc.applyMixer(select), true);
    await assert.rejects(pending, { name: 'AbortError' });
    assert.throws(() => doc.applyMixer(select), /stale project revision/i);
    assert.equal(apply({ type: 'setMetersEnabled', enabled: true }), true);
    const snapshot = doc.mixerSnapshot();
    assert.equal(snapshot.metersEnabled, true);
    assert.equal(snapshot.meterProfile, 'k12-rms-peak');
    assert.deepEqual(snapshot.channels, channels);
    assert.equal(await doc.compile(), realtime);
    assert.equal(await doc.compile({ disk: true }), disk);
    assert.deepEqual(await doc.compileWithBindings({ emitMetering: true }), metered);
    assert.deepEqual(await doc.compileWithBindings({ disk: true, emitMetering: true }), {
      csdText: disk,
    });

    assert.equal(apply({ type: 'setMetersEnabled', enabled: false }), true);
    const saved = doc.saveXml();
    assert.match(saved, /<enableMeters>false<\/enableMeters>/);
    assert.match(saved, /<meterProfile>k12-rms-peak<\/meterProfile>/);
    assert.ok(doc.load(saved, 'meters-saved.blue', 'reopen').ok);
    assert.throws(() => doc.applyMixer(select), /wrong document/i);
    assert.equal(doc.saveXml(), saved);
    assert.equal(doc.mixerSnapshot().metersEnabled, false);
    assert.equal(doc.mixerSnapshot().meterProfile, 'k12-rms-peak');
    assert.equal(doc.mixerSnapshot().outputChannels, 2);
  },
);

test(
  'mixed Mixer paste commits once and rejects a bad later member before aborting compilation',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const report = doc.load(readFileSync(fixture, 'utf8'), 'mixer.blue', 'chain');
    assert.ok(report.ok, JSON.stringify(report.diagnostics));
    const [source, bus, master] = doc.mixerSnapshot().channels;
    const { document } = doc.patch(null, {});
    const apply = (op) => doc.applyMixer({ document, revision: doc.revision(), op });
    apply({ type: 'addSend', channel: source.id, tap: 'pre', destination: bus.id });
    const snapshot = doc.mixerSnapshot();
    const original = snapshot.channels[0].pre[0];
    const effect = { type: 'effect', effect: doc.copyEffect(master.pre[0].id) };
    const send = { type: 'send', send: doc.copySend(original.id) };
    const paste = {
      type: 'pasteChainEntries',
      channel: source.id,
      tap: 'pre',
      after: null,
      entries: [effect, send, effect],
    };
    const revision = doc.revision();
    const xml = doc.saveXml();
    const pending = doc.compile();
    for (const invalid of [
      { ...paste, entries: [] },
      { ...paste, after: master.pre[0].id },
      { ...paste, entries: [effect, ['send', send.send]] },
      { ...paste, entries: [effect, { ...send, target: original.id }] },
      { ...paste, entries: [effect, { ...send, type: 'restore' }] },
      { ...paste, entries: [effect, { type: 'send', send: Object.values(send.send) }] },
      {
        ...paste,
        entries: [send, { type: 'effect', effect: { ...effect.effect, document: 'other' } }],
      },
    ])
      assert.throws(() => apply(invalid));
    assert.throws(() => apply({ ...paste, channel: bus.id }), /feedback/i);
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), xml);
    assert.deepEqual(doc.mixerSnapshot(), snapshot);
    await pending;

    const stale = doc.compile();
    assert.equal(apply(paste), true);
    await assert.rejects(stale, { name: 'AbortError' });
    assert.equal(doc.revision(), revision + 1);
    const chain = doc.mixerSnapshot().channels[0].pre;
    assert.deepEqual(chain[0], original);
    assert.deepEqual(
      chain.map(({ kind }) => kind),
      ['send', 'effect', 'send', 'effect'],
    );
    assert.equal(new Set(chain.map(({ id }) => id)).size, 4);
    assert.equal(chain[2].send.destination, bus.id);
    assert.notEqual(chain[2].send.parameterId, original.send.parameterId);
    assert.notEqual(doc.copyEffect(chain[1].id).effectXml, doc.copyEffect(chain[3].id).effectXml);
  },
);
