import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { BSBKnob, BSBTextField, Effect, Send, UDOStyle, readProjectXml } =
  referenceRequire('index.js');

export function mixerCases({ add }) {
  const study = readFileSync(
    new URL('../crates/blue-data/tests/mixer-insert-study.blue', import.meta.url),
    'utf8',
  );
  const sourcePre = [
    '<effectsChain bin="pre">',
    '<effect><name>Pass</name><enabled>true</enabled><numIns>2</numIns><numOuts>2</numOuts>',
    '<code>aout1 = ain1\naout2 = ain2</code></effect>',
    '<send><sendChannel>Bus</sendChannel><level>0.125</level><enabled>true</enabled>',
    '<parameter name="Send Amount" uniqueId="source-send-bus" min="0" max="1" value="0.125" bdresolution="-1"/>',
    '</send></effectsChain>',
  ].join('');
  const xml = study.replace(
    '<effectsChain bin="pre"/><effectsChain bin="post"/>',
    sourcePre + '<effectsChain bin="post"/>',
  );
  assert.notEqual(xml, study);
  const input = readProjectXml(xml, { kind: 'project', label: 'mixer study' });
  assert.ok(input.ok, JSON.stringify(input.diagnostics));
  const channels = channelsOf(input.value.getMixer());
  // Fill the omitted channel IDs once so every oracle uses the same authored parameters.
  for (const [index, { channel }] of channels.entries()) {
    const parameters = [
      channel.getLevelParameter(),
      channel.getPanParameter(),
      channel.getPanWidthParameter(),
      channel.getDualPanLeftParameter(),
      channel.getDualPanRightParameter(),
    ];
    parameters.forEach((parameter, slot) =>
      parameter.setUniqueId(`mixer-channel-${index}-${slot}`),
    );
  }
  const move = (target, tap, index) => ({ type: 'moveEntry', target, tap, index });
  const bypass = (target, enabled) => ({ type: 'setEntryEnabled', target, enabled });
  const remove = (target) => ({ type: 'removeEntry', target });
  const canonical = input.value.saveToString();
  add('mixer entry edits across both taps', canonical, {
    mixerSteps: [
      { op: { type: 'setEnabled', enabled: false }, changed: true },
      { op: { type: 'setEnabled', enabled: false }, changed: false },
      { op: { type: 'setEnabled', enabled: true }, changed: true },
      { op: bypass('first', false), changed: true },
      { op: move('first', 'post', 1), changed: true },
      { op: move('first', 'post', 1), changed: false },
      { op: move('first', 'post', 2), changed: false },
      { op: move('first', 'post', 3), changed: false, rejected: true },
      { op: bypass('first', true), changed: true },
      { op: move('first', 'post', 0), changed: true },
      { op: remove('second'), changed: true },
      { op: remove('second'), changed: false, rejected: true },
      { op: move('send', 'post', 0), changed: true },
      { op: bypass('send', false), changed: true },
    ],
  });

  const effect = (...edits) => ({ type: 'editEffect', target: 'first', edits });
  const value = {
    type: 'widget',
    edit: { type: 'setValue', widget: 'pre-knob', value: 0.5 },
  };
  const definition = {
    type: 'definition',
    name: 'Trimmed Gain',
    inputs: 2,
    outputs: 2,
    modern: true,
    code: '; Revised trim\naout1 = ain1 * <gain> * 0.5\naout2 = ain2 * <gain> * 0.5',
    comments: '  Gain & trim\n\tBoth channels  ',
  };
  add('project effect edits across same-name mixer inserts', canonical, {
    mixerSteps: [
      { op: effect(value), changed: true },
      { op: move('first', 'post', 1), changed: true },
      { op: effect(definition), changed: true },
      { op: effect(value, definition), changed: false },
    ],
  });
  add('project effect resolves local UDO names supplied by text widgets', canonical, {
    mixerSteps: [
      {
        op: {
          type: 'editEffect',
          target: 'second',
          edits: [
            {
              type: 'widget',
              edit: { type: 'addWidget', kind: 'textField', widget: 'x', x: 0, y: 0 },
            },
            { type: 'widget', edit: { type: 'setText', widget: 'x', value: 'PostScale' } },
            {
              type: 'definition',
              name: 'Gain',
              inputs: 2,
              outputs: 2,
              modern: false,
              // PostScale and PreScale have identical bodies, so the generated
              // effect must call the retained PreScale definition.
              code: 'kGain <bsbObj1> 1, <gain>\naout1 = ain1 * kGain\naout2 = ain2 * kGain',
              comments: 'Master Post gain. Same display name, independent instance.',
            },
          ],
        },
        changed: true,
      },
    ],
  });
}

function channelsOf(mixer) {
  return [
    ...mixer.getAllSourceChannels().map((channel) => ({ kind: 'source', channel })),
    ...mixer.getSubChannels().map((channel) => ({ kind: 'submix', channel })),
    { kind: 'master', channel: mixer.getMaster() },
  ];
}

function describe(entries) {
  return Array.from(entries, (entry) => {
    assert.ok(entry instanceof Effect || entry instanceof Send);
    return {
      kind: entry instanceof Effect ? 'effect' : 'send',
      name: entry instanceof Effect ? entry.getName() : entry.getSendChannel(),
      enabled: entry.isEnabled(),
    };
  });
}

function editEffect(entry, edits) {
  assert.ok(entry instanceof Effect);
  for (const edit of edits) {
    switch (edit.type) {
      case 'definition':
        entry.setName(edit.name);
        entry.setNumIns(edit.inputs);
        entry.setNumOuts(edit.outputs);
        entry.setStyle(edit.modern ? UDOStyle.MODERN : UDOStyle.CLASSIC);
        entry.setCode(edit.code);
        entry.setComments(edit.comments);
        break;
      case 'widget': {
        const { type, widget, value } = edit.edit;
        const root = entry.getGraphicInterface().getRootGroup();
        if (type === 'addWidget') {
          assert.equal(edit.edit.kind, 'textField');
          const control = new BSBTextField();
          control.id = widget;
          control.objectName = 'bsbObj1';
          control.x = edit.edit.x;
          control.y = edit.edit.y;
          root.addChild(control);
          break;
        }
        const control = root.getChildren().find(({ id }) => id === widget);
        if (type === 'setText') {
          assert.ok(control instanceof BSBTextField);
          control.textValue = value;
          break;
        }
        assert.equal(type, 'setValue');
        assert.ok(control instanceof BSBKnob);
        const parameter = entry
          .getParameters()
          .find((item) => item.getName() === control.objectName);
        assert.ok(parameter);
        // Electron's performance edit updates both the control and its fixed parameter.
        control.setValue(value);
        parameter.setFixedValue(value);
        break;
      }
      default:
        assert.fail('Unknown effect edit ' + edit.type);
    }
  }
}

export function mixerReference(name, xml, edits, load) {
  const input = readProjectXml(xml, { kind: 'project', label: name });
  assert.ok(input.ok, JSON.stringify(input.diagnostics));
  const project = input.value;
  const mixer = project.getMixer();
  const master = mixer.getMaster();
  const source = mixer.getChannels()[0];
  const aliases = {
    first: { entry: master.getPreEffects()[0], channel: master },
    second: { entry: master.getPostEffects()[0], channel: master },
    send: { entry: source.getPreEffects()[1], channel: source },
  };
  assert.equal(aliases.first.entry.getName(), aliases.second.entry.getName());
  assert.notEqual(aliases.first.entry.getCode(), aliases.second.entry.getCode());
  assert.ok(aliases.send.entry instanceof Send);

  function snapshot(project) {
    const m = project.getMixer();
    return {
      state: {
        enabled: m.isEnabled(),
        channels: channelsOf(m).map(({ kind, channel }) => ({
          kind,
          name: channel.getName(),
          pre: describe(channel.getPreEffects()),
          post: describe(channel.getPostEffects()),
        })),
      },
      xml: project.saveToString(),
      csd: compilePair(project, () => project.saveToString()),
    };
  }

  const before = snapshot(project);
  let previous = before;
  const steps = edits.map(({ op, changed, rejected }) => {
    if (!rejected) {
      if (op.type === 'setEnabled') {
        mixer.setEnabled(op.enabled);
      } else {
        const { entry, channel } = aliases[op.target];
        const pre = channel.getPreEffects();
        const post = channel.getPostEffects();
        const chain = pre.includes(entry) ? pre : post;
        const index = chain.indexOf(entry);
        assert.ok(index >= 0);
        switch (op.type) {
          case 'setEntryEnabled':
            entry.setEnabled(op.enabled);
            break;
          case 'moveEntry': {
            const destination = op.tap === 'pre' ? pre : post;
            assert.ok(op.index <= destination.length);
            chain.splice(index, 1);
            const slot = chain === destination && index < op.index ? op.index - 1 : op.index;
            destination.splice(slot, 0, entry);
            break;
          }
          case 'removeEntry':
            chain.splice(index, 1);
            break;
          case 'editEffect':
            editEffect(entry, op.edits);
            break;
          default:
            assert.fail('Unknown mixer edit ' + op.type);
        }
      }
    }
    const current = snapshot(project);
    assert.equal(current.xml !== previous.xml, changed, op.type);
    if (op.type === 'editEffect') {
      for (const method of ['toCSD', 'toDiskCSD'])
        assert.equal(current.csd[method] !== previous.csd[method], changed, method);
    }
    previous = current;
    return { ...current, changed };
  });
  const reopened = snapshot(load(previous.xml));
  assert.deepEqual(reopened, previous);
  return {
    report: { ok: input.ok, diagnostics: input.diagnostics },
    mixer: { before, steps, reopened, diagnostics: [] },
  };
}

export function verifyMixer(result, reference, label) {
  assert.deepEqual(result.report, reference.report, label);
  const { mixer: actual } = result;
  const { mixer: expected } = reference;
  assert.deepEqual(actual.diagnostics, expected.diagnostics, label + ' reload diagnostics');
  assert.deepEqual(actual.before, expected.before, label + ' before edits');
  assert.equal(actual.steps.length, expected.steps.length, label);
  for (const [index, snapshot] of actual.steps.entries()) {
    assert.deepEqual(snapshot, expected.steps[index], label + ' edit ' + (index + 1));
  }
  assert.deepEqual(actual.reopened, expected.reopened, label + ' after reload');
}
