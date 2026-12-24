import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { applyReferenceDefinition, opcodeListReference } from './project-opcodes.mjs';
import { referenceRequire } from './reference-build.mjs';

const reference = referenceRequire('index.js');
const { createDefaultBsbLine } = referenceRequire(
  'instruments/blue-synth-builder/bsb-line-object.js',
);
const {
  PythonInstrument,
  JavaScriptInstrument,
  BlueX7,
  decodeBankVoice,
  decodeSingleVoice,
  BlueSynthBuilder,
  GenericInstrument,
  Preset,
  readProjectXml,
  Channel,
  Effect,
  Send,
} = reference;

// Run Electron's Orchestra and Mixer reconciliation from its live sources. The
// project editor is not part of a package build, so transpile it here.
const typescript = createRequire(new URL('../../packages/blue-data/package.json', import.meta.url))(
  'typescript',
);
const modules = new Map();
function appModule(url) {
  if (modules.has(url.href)) return modules.get(url.href).exports;
  const module = { exports: {} };
  modules.set(url.href, module);
  const { outputText } = typescript.transpileModule(readFileSync(url, 'utf8'), {
    compilerOptions: {
      module: typescript.ModuleKind.CommonJS,
      target: typescript.ScriptTarget.ES2022,
    },
  });
  new Function('require', 'module', 'exports', outputText)(
    (id) => (id === '@blue/data' ? reference : appModule(new URL(id + '.ts', url))),
    module,
    module.exports,
  );
  return module.exports;
}
const editor = new URL(
  '../../packages/blue-app/src/shared/project-editor/patch-document.ts',
  import.meta.url,
);

// GPUI keeps a channel without an instrument, which Electron drops. It also
// gives a channel without a link to the instrument its name gives, where
// Electron takes the one at its position. Set the former aside for an edit.
function prepareMixer(project) {
  const channels = project.getMixer().getChannels();
  const ids = new Set(
    project
      .getArrangement()
      .getArrangement()
      .map((a) => a.arrangementId),
  );
  const order = [...channels];
  for (const channel of order) {
    const name = channel.getName();
    if (channel.getAssociation() || !ids.has(name)) continue;
    if (!order.some((other) => other.getAssociation() === name)) channel.setAssociation(name);
  }
  const leftovers = order.filter((c) => !ids.has(c.getAssociation()));
  for (const channel of leftovers) channels.splice(channels.indexOf(channel), 1);
  return { order, leftovers };
}

// Apply Electron's channel rules after an Orchestra edit, then the differences
// that GPUI intends: a channel named after its instrument follows a rename, new
// channels take GPUI's parameter identities, instruments that share an ID share
// one channel, a removed channel takes its automation lines and a leftover
// gives up an ID that an instrument takes.
function followMixer(project, known, renamed, { order, leftovers, renumbers }) {
  const mixer = project.getMixer();
  if (renamed) {
    const channel = [...known].find((c) => c.getAssociation() === renamed.id);
    if (channel?.getName() === renamed.from) channel.setName(renamed.to);
  }
  appModule(new URL('snapshot-mixer-orchestra.ts', editor)).reconcileMixerWithArrangement(project);
  const channels = mixer.getChannels();
  const linked = new Set();
  for (let index = 0; index < channels.length;) {
    const id = channels[index].getAssociation();
    if (linked.has(id)) channels.splice(index, 1);
    else {
      linked.add(id);
      index += 1;
    }
  }
  for (const channel of order) {
    if (leftovers.includes(channel) || channels.includes(channel)) continue;
    for (const { id } of parameterSlots(channel)) {
      for (const group of project.getScore()) {
        for (const layer of group) layer.getAutomationParameters().removeParameterId(id);
      }
    }
  }
  // Channels keep their places. A renumber moves one, which Electron does too.
  if (renumbers) assert.equal(leftovers.length, 0);
  else {
    const kept = order.filter((c) => leftovers.includes(c) || channels.includes(c));
    for (const [index, channel] of channels.entries()) {
      if (order.includes(channel)) continue;
      const later = channels.slice(index + 1).find((c) => kept.includes(c));
      kept.splice(later ? kept.indexOf(later) : kept.length, 0, channel);
    }
    for (const channel of leftovers) {
      if (linked.has(channel.getAssociation())) channel.setAssociation('');
    }
    channels.splice(0, channels.length, ...kept);
  }
  for (const channel of mixer.getAllSourceChannels()) {
    if (known.has(channel)) continue;
    parameterSlots(channel).forEach(({ parameter }, slot) =>
      parameter.setUniqueId(`mixer-instrument-${channel.getAssociation()}-parameter-${slot}`),
    );
  }
}

function parameterSlots(channel) {
  return [
    channel.getLevelParameter(),
    channel.getPanParameter(),
    channel.getPanWidthParameter(),
    channel.getDualPanLeftParameter(),
    channel.getDualPanRightParameter(),
  ].map((parameter) => ({ parameter, id: parameter.getUniqueId() }));
}

// Projects whose channels Electron and GPUI treat differently.
function mixerChannelCases(add, canonical) {
  const channel = (name, association, level) => {
    const next = new Channel();
    next.setName(name);
    next.setAssociation(association);
    next.setLevel(level);
    return next;
  };
  const project = (ids, channels, prepare) => {
    const input = readProjectXml(canonical, { kind: 'project', label: 'Mixer channels' });
    assert.ok(input.ok, JSON.stringify(input.diagnostics));
    const arrangement = input.value.getArrangement();
    const list = input.value.getMixer().getChannels();
    list.splice(0, list.length, ...channels);
    for (const id of ids) arrangement.addInstrumentAtIndex(new GenericInstrument(), 9, id);
    prepare?.(input.value);
    return input.value.saveToString();
  };
  const step = (op, spec) => ({ op, outcome: op.type, ...spec });
  const added = step({ type: 'add' }, { remember: 'new' });
  // Difference: Electron gives the first instrument the channel named "2".
  add(
    'arrangement channels without links match by name, not position',
    project(['2'], [channel('2', '', -6), channel('1', '', -3)]),
    { arrangementSteps: [added] },
  );
  // Difference: Electron drops the leftover, or gives its settings to the new
  // instrument that takes its ID.
  add(
    'arrangement a leftover channel gives up the ID a new instrument takes',
    project([], [channel('1', '1', 0), channel('Old', '2', -9)]),
    { arrangementSteps: [added] },
  );
  // Difference: Electron lists one channel twice for instruments that share an ID.
  add(
    'arrangement instruments that share an ID share one channel',
    project(['1', '2'], [channel('1', '1', -3), channel('2', '2', 0)]),
    { arrangementSteps: [added] },
  );
  // Difference: Electron leaves the lines of the removed channel on the layer.
  add(
    'arrangement removal takes the channel with its effects, Sends and lines',
    project(['2'], [channel('1', '1', 0), channel('2', '2', -3)], (p) => {
      const removed = p.getMixer().getChannels()[1];
      const effect = new Effect();
      effect.setName('Gain');
      removed.getPreEffects().push(effect);
      const send = new Send();
      send.setSendChannel('Master');
      removed.getPostEffects().push(send);
      const level = removed.getLevelParameter();
      level.setAutomationEnabled(true);
      p.getScore()[0][0].getAutomationParameters().addParameterId(level.getUniqueId());
    }),
    { arrangementSteps: [step({ type: 'remove', target: '2' })] },
  );
}

// Alias the original assignments by their authored IDs and bind new aliases at
// creation. Renumbered targets are used through their original aliases.
export function arrangementCases({ add, canonical }) {
  mixerChannelCases(add, canonical);
  const study = readFileSync(new URL('../fixtures/bsb-controls.blue', import.meta.url), 'utf8');
  const move = {
    type: 'moveWidgets',
    positions: [
      { widget: 'gain-control', x: 25, y: 18 },
      { widget: 'head', x: 130, y: 10 },
    ],
  };
  // Materialize the fixture's missing default mixer parameter IDs once so
  // every implementation starts with the same exact history snapshots.
  const seed = readProjectXml(study, { kind: 'project', label: 'BSB design' });
  assert.ok(seed.ok, JSON.stringify(seed.diagnostics));
  add('arrangement BSB design grid and nested geometry', seed.value.saveToString(), {
    arrangementSteps: [
      { edit: { type: 'setGrid', style: 'LINE', width: 8, height: 12, snap: true } },
      { edit: move },
      { edit: move, noop: true },
      { edit: { type: 'resize', widget: 'gain-control', width: 75 } },
      { edit: { type: 'resizeFrom', widget: 'gain-control', width: 80, x: 20, y: 18 } },
      {
        edit: {
          type: 'setProperty',
          widget: 'head',
          property: { type: 'label', value: 'Nested & measured' },
        },
      },
      {
        edit: {
          type: 'setProperty',
          widget: 'section',
          property: { type: 'titleEnabled', value: false },
        },
      },
      { edit: { type: 'removeWidgets', widgets: ['head'] } },
    ].map(({ edit, noop }) => ({
      op: { type: 'bsb', target: '1', edit },
      outcome: noop ? null : 'bsb',
    })),
  });
  add('arrangement BSB preset capture and recall', seed.value.saveToString(), {
    arrangementSteps: [
      { type: 'presets', edit: { kind: 'addPreset', parent: [], name: 'Capture', id: 'capture' } },
      { type: 'recall', preset: 'loud' },
      { type: 'presets', edit: { kind: 'update', id: 'loud' } },
      { type: 'presets', edit: { kind: 'synchronize' } },
      { type: 'recall', preset: 'capture' },
    ].map((edit) => ({ op: { type: 'bsb', target: '1', edit }, outcome: 'bsb' })),
  });
  // Dropdown items and line definitions. The code reads one authored line and
  // one added line, and the dropdown has a bound automatable parameter.
  const entries = readProjectXml(
    study
      .replace('&lt;envelope_curve&gt;', '&lt;envelope_curve&gt; &lt;envelope_line1&gt;')
      .replace('0,0 0.25,1 1,0', '0,0.25 0.25,1 1,0.75')
      .replace(
        '<objectName>wave</objectName>',
        '<objectName>wave</objectName><automationAllowed>true</automationAllowed>',
      )
      .replace(
        '</parameterList>',
        '<parameter name="wave" uniqueId="wave-id" min="0" max="1" value="0" bdresolution="1"/></parameterList>',
      ),
    { kind: 'project', label: 'BSB entries' },
  );
  assert.ok(entries.ok, JSON.stringify(entries.diagnostics));
  const item = (edit) => ({ type: 'dropdownItem', widget: 'wave', edit });
  const line = (edit) => ({ type: 'lineDefinition', widget: 'envelope', edit });
  add('arrangement BSB dropdown items and lines', entries.value.saveToString(), {
    arrangementSteps: [
      item({ type: 'add', item: 'noise' }),
      item({ type: 'setName', item: 'noise', name: 'Noise & <hum>' }),
      item({ type: 'setValue', item: 'noise', value: '' }),
      item({ type: 'move', item: 'sine', to: 2 }),
      { type: 'selectItem', widget: 'wave', item: 'noise' },
      item({ type: 'remove', item: 'noise' }),
      item({ type: 'add', item: 'last' }),
      item({ type: 'setValue', item: 'last', value: '7' }),
      line({ type: 'add' }),
      line({ type: 'add' }),
      line({ type: 'setName', index: 1, expected: 'line0', name: 'bright & new' }),
      line({ type: 'setRange', index: 2, expected: 'line1', minimum: -2, maximum: 0.75 }),
      line({ type: 'setColor', index: 0, expected: 'curve', color: 0xff123456 | 0 }),
      line({ type: 'setLinked', index: 0, expected: 'curve', linked: true }),
      line({ type: 'move', index: 0, expected: 'curve', to: 2 }),
      line({ type: 'remove', index: 0, expected: 'bright & new' }),
    ].map((edit) => ({ op: { type: 'bsb', target: '1', edit }, outcome: 'bsb' })),
  });
  const opcodeStudy = readFileSync(
    new URL('../fixtures/instrument-udos.blue', import.meta.url),
    'utf8',
  );
  const opcodeSeed = readProjectXml(opcodeStudy, { kind: 'project', label: 'Instrument UDOs' });
  assert.ok(opcodeSeed.ok, JSON.stringify(opcodeSeed.diagnostics));
  const local = (target, edit, spec = {}) => ({
    op: { type: 'opcode', target, edit },
    outcome: 'opcode',
    ...spec,
  });
  const copiedCode = 'aSignal xin\nxout aSignal * 0.875';
  add('arrangement instrument UDO ownership and aliases', opcodeSeed.value.saveToString(), {
    arrangementSteps: [
      local(
        '1',
        { kind: 'edit', id: 0, code: 'xout 0' },
        { opcodeOwner: '2', reject: true, outcome: null },
      ),
      local('1', { kind: 'edit', id: 0, code: 'aSignal xin\nxout aSignal * 0.625' }),
      local('2', {
        kind: 'edit',
        id: 0,
        code: 'xout aSignal * 2',
        comments: 'Independent BSB body',
      }),
      local('2', { kind: 'duplicate', id: 0 }, { createdName: 'ToneGainCopy' }),
      local('2', { kind: 'move', id: 1, to: 0 }),
      local('2', { kind: 'remove', id: 0 }),
      { op: { type: 'renumber', target: '1', id: '4' }, outcome: 'renumber' },
      {
        op: { type: 'paste', insertAfter: '2' },
        copy: '1',
        pasteId: '3',
        remember: 'copy',
        outcome: 'paste',
      },
      local('copy', { kind: 'edit', id: 0, code: copiedCode }),
      local('copy', { kind: 'edit', id: 0, code: copiedCode }, { outcome: null }),
    ],
  });
  const voice = [
    '<instrumentAssignment arrangementId="7" isEnabled="true">',
    '<instrument type="blue.orchestra.GenericInstrument">',
    '<name>Sine</name><instrumentText>; second Sine</instrumentText>',
    '<opcodeList><udo><opcodeName>ArrangeGain</opcodeName><inTypes>a</inTypes>',
    '<outTypes>a</outTypes><codeBody>ain xin&#10;xout ain * 0.5</codeBody></udo></opcodeList>',
    '</instrument></instrumentAssignment>',
  ].join('');
  add(
    'arrangement create BSB and convert a GenericInstrument with a local UDO',
    canonical.replace('</arrangement>', voice + '</arrangement>'),
    {
      arrangementSteps: [
        { op: { type: 'addBsb' }, remember: 'builder', outcome: 'add' },
        { op: { type: 'convertGenericToBsb', target: 'builder' }, reject: true, outcome: null },
        {
          edit: {
            target: '7',
            text: 'aLead oscili 0.1, p4\naOut ArrangeGain aLead\nouts aOut, aOut',
            comment: 'Converted & retained\n\tcomment',
            globalOrc: 'giBuilder init 1',
            globalSco: '; retained score',
          },
        },
        { op: { type: 'convertGenericToBsb', target: '7' }, outcome: 'convert' },
        { op: { type: 'convertGenericToBsb', target: '7' }, reject: true, outcome: null },
        { op: { type: 'rename', target: '7', name: 'Converted' }, outcome: 'rename' },
        { op: { type: 'rename', target: 'builder', name: 'Independent' }, outcome: 'rename' },
      ],
    },
  );
  const standalone =
    '<instrument type="blue.orchestra.GenericInstrument"><name>From file</name><instrumentText>; standalone</instrumentText><comment>Retain &amp; reload</comment></instrument>';
  add(
    'arrangement import after a row and replace a disabled builder',
    canonical.replace('</arrangement>', voice + '</arrangement>'),
    {
      arrangementSteps: [
        { op: { type: 'convertGenericToBsb', target: '7' }, outcome: 'convert' },
        { op: { type: 'setEnabled', target: '7', enabled: false }, outcome: 'disable' },
        {
          op: { type: 'importInstrument', insertAfter: '1', xml: standalone },
          remember: 'file',
          outcome: 'import',
        },
        {
          op: { type: 'importInstrument', insertAfter: '1', xml: '<udo/>' },
          reject: true,
          outcome: null,
        },
        { op: { type: 'replaceWithGeneric', target: '7' }, outcome: 'replace' },
        { op: { type: 'replaceWithGeneric', target: '7' }, outcome: null },
        { op: { type: 'rename', target: 'file', name: 'Separate voice' }, outcome: 'rename' },
      ],
    },
  );
  // Exercise history without invoking a script host on either side.
  for (const [language, text] of [
    ['Python', 'raise Exception("must stay inert")'],
    ['JavaScript', 'throw new Error("must stay inert")'],
  ]) {
    add('arrangement ' + language + ' instrument authoring', canonical, {
      arrangementSteps: [
        { op: { type: 'add' + language }, remember: 'script', outcome: 'add' },
        {
          edit: {
            target: 'script',
            text,
            globalOrc: '; authored orchestra',
            globalSco: '; authored score',
            comment: 'Separate & retained',
          },
        },
        { op: { type: 'rename', target: 'script', name: 'Script ' + language }, outcome: 'rename' },
      ],
    });
  }
  const preserved =
    '<instrumentAssignment arrangementId="Py" isEnabled="false"><instrument type="blue.orchestra.PythonInstrument"><name>Keep Me</name><instrumentText># retained source</instrumentText></instrument></instrumentAssignment>';
  const xml = canonical.replace('</arrangement>', voice + preserved + '</arrangement>');
  add('arrangement assignment edits, Generic text and detached paste', xml, {
    arrangementSteps: [
      { op: { type: 'add' }, remember: 'new', outcome: 'add' },
      {
        edit: {
          target: '7',
          text: 'aLead oscili 0.1, p4\naOut ArrangeGain aLead\nouts aOut, aOut',
          comment: 'Edits & notes\n\twith indentation',
          globalOrc: 'giVoice<INSTR_NAME> init 1',
          globalSco: '; instrument <INSTR_ID>',
        },
      },
      { op: { type: 'rename', target: '7', name: 'New & Lead' }, outcome: 'rename' },
      { op: { type: 'renumber', target: '7', id: ' 4 ' }, outcome: 'renumber' },
      { op: { type: 'setEnabled', target: '7', enabled: false }, outcome: 'disable' },
      { op: { type: 'setEnabled', target: '7', enabled: false }, outcome: null },
      {
        op: { type: 'paste', insertAfter: '1' },
        copy: '7',
        // Electron's unified-library insertion fills the available numeric gap.
        pasteId: '2',
        remember: 'paste',
        outcome: 'paste',
      },
      { op: { type: 'rename', target: '7', name: 'Source only' }, outcome: 'rename' },
      { op: { type: 'remove', target: '7' }, outcome: 'remove' },
      { op: { type: 'remove', target: 'new' }, outcome: 'remove' },
      { op: { type: 'setEnabled', target: 'paste', enabled: false }, outcome: 'disable' },
      { op: { type: 'setEnabled', target: 'paste', enabled: true }, outcome: 'enable' },
    ],
  });
}

// Electron's editors replace the whole list. Build the list their controls
// produce and let the live model store it. Electron keeps the selected index;
// GPUI intentionally keeps the selected item.
function editDropdownItems(instr, { widget, edit }) {
  const node = instr.getGraphicInterface().findWidgetById(widget);
  const items = node.dropdownItems.map((item) => ({ ...item }));
  const selected = items[node.selectedIndex]?.uniqueId;
  const at = items.findIndex((item) => item.uniqueId === edit.item);
  if (edit.type === 'add') {
    items.push({ name: 'New Item', value: String(items.length), uniqueId: edit.item });
  } else if (edit.type === 'remove') items.splice(at, 1);
  else if (edit.type === 'move') items.splice(edit.to, 0, ...items.splice(at, 1));
  else if (edit.type === 'setName') items[at].name = edit.name;
  else items[at].value = edit.value;
  const kept = items.findIndex((item) => item.uniqueId === selected);
  const selectedIndex =
    kept >= 0 ? kept : Math.max(0, Math.min(node.selectedIndex, items.length - 1));
  instr.updateWidgetProperties(widget, { dropdownItems: items, selectedIndex });
}

function editLines(instr, { widget, edit }) {
  const lines = instr
    .getGraphicInterface()
    .findWidgetById(widget)
    .lines.map((line) => ({ ...line, points: line.points.map((point) => ({ ...point })) }));
  const line = lines[edit.index];
  if (edit.type !== 'add') assert.equal(line.varName, edit.expected);
  if (edit.type === 'add') lines.push(createDefaultBsbLine(lines));
  else if (edit.type === 'remove') lines.splice(edit.index, 1);
  else if (edit.type === 'move') lines.splice(edit.to, 0, ...lines.splice(edit.index, 1));
  else if (edit.type === 'setName') line.varName = edit.name;
  else if (edit.type === 'setRange') Object.assign(line, { min: edit.minimum, max: edit.maximum });
  else if (edit.type === 'setColor')
    line.color = '#' + (edit.color >>> 0).toString(16).slice(2);
  else {
    line.endPointsLinked = edit.linked;
    if (edit.linked) line.points.at(-1).y = line.points[0].y;
  }
  instr.updateWidgetProperties(widget, { lines });
}

export function arrangementReference(name, xml, steps, inspect, load) {
  const input = readProjectXml(xml, { kind: 'project', label: name });
  assert.ok(input.ok, JSON.stringify(input.diagnostics));
  const project = input.value;
  const arrangement = project.getArrangement();
  const aliases = new Map(arrangement.getArrangement().map((a) => [a.arrangementId, a]));
  const includeOpcodes = steps.some(({ op }) => op?.type === 'opcode');
  const snapshot = (p) => ({
    targets: inspect(p),
    ...(includeOpcodes && {
      udoLists: {
        project: opcodeListReference(p.getOpcodeList()),
        instruments: p
          .getArrangement()
          .getArrangement()
          .filter(
            ({ instr }) =>
              instr instanceof GenericInstrument ||
              instr instanceof BlueSynthBuilder ||
              instr instanceof PythonInstrument ||
              instr instanceof JavaScriptInstrument,
          )
          .map(({ arrangementId, instr }) => ({
            arrangementId,
            ...opcodeListReference(instr.getOpcodeList()),
          })),
      },
    }),
    xml: p.saveToString(),
    // Never evaluate authored scripts in the reference builder.
    csd: p
      .getArrangement()
      .getArrangement()
      .some(
        ({ instr, enabled }) =>
          enabled && (instr instanceof PythonInstrument || instr instanceof JavaScriptInstrument),
      )
      ? {}
      : compilePair(p, () => p.saveToString()),
  });
  const before = snapshot(project);
  if (includeOpcodes) {
    for (const csd of Object.values(before.csd)) {
      assert.match(csd, /opcode ToneGain,a,a/);
      assert.match(csd, /opcode uniqueUDO0,a,a/);
      assert.match(csd, /opcode uniqueUDO1\(aSignal\):a/);
      assert.match(csd, /aWet uniqueUDO0 aDry/);
      assert.match(csd, /aWet uniqueUDO1 aDry/);
    }
  }
  const snapshots = steps.map((step) => {
    const { op, edit, copy, pasteId, remember, outcome, reject, createdName } = step;
    const prior = project.saveToString();
    let renamed;
    const known = new Set(project.getMixer().getAllSourceChannels());
    // Edits inside one instrument do not touch the Mixer in GPUI.
    const followed =
      outcome && !edit && !['bsb', 'blueX7', 'opcode'].includes(op.type)
        ? { ...prepareMixer(project), renumbers: op.type === 'renumber' }
        : undefined;
    if (edit && aliases.get(edit.target).instr instanceof BlueX7) {
      const instrument = aliases.get(edit.target).instr;
      instrument.setCsoundPostCode(edit.text);
      instrument.setComment(edit.comment);
    } else if (edit) {
      const instrument = aliases.get(edit.target).instr;
      assert.ok(
        instrument instanceof GenericInstrument ||
          instrument instanceof PythonInstrument ||
          instrument instanceof JavaScriptInstrument,
      );
      instrument.setText(edit.text);
      instrument.setComment(edit.comment);
      instrument.setGlobalOrc(edit.globalOrc);
      instrument.setGlobalSco(edit.globalSco);
    } else {
      const target = aliases.get(op.target);
      switch (op.type) {
        case 'blueX7': {
          const { instr } = target;
          const change = op.edit;
          switch (change.type) {
            case 'setControl':
              instr.applyFixedValue(change.key, change.value);
              break;
            case 'setEnvelopePoint': {
              const point = { rate: change.rate, level: change.level };
              if (change.operator === undefined) instr.setPitchEnvelopePoint(change.stage, point);
              else instr.setOperatorEnvelopePoint(change.operator, change.stage, point);
              break;
            }
            case 'importSysex': {
              const bytes = new Uint8Array(change.bytes);
              if (reject) assert.throws(() => decodeBankVoice(bytes, change.slot));
              else if (change.slot === undefined)
                instr.replaceVoice(decodeSingleVoice(bytes).voice);
              else {
                const { voice } = decodeBankVoice(bytes, change.slot);
                voice.common.operatorEnabled = [...instr.getVoice().common.operatorEnabled];
                instr.replaceVoice(voice);
              }
              break;
            }
            default:
              assert.fail('Unexpected BlueX7 fixture');
          }
          break;
        }
        case 'opcode':
          // The Rust authoring boundary rejects owner mismatches before mutation.
          if (!reject) {
            applyReferenceDefinition(
              target.instr.getOpcodeList(),
              { edit: op.edit, createdName },
              reference,
            );
          }
          break;
        case 'bsb': {
          const { instr } = target;
          const change = op.edit;
          const tree = instr.getGraphicInterface();
          switch (change.type) {
            case 'recall':
              assert.ok(instr.applyPreset(change.preset));
              break;
            case 'presets': {
              const group = instr.getPresetGroup();
              const { edit } = change;
              if (edit.kind === 'addPreset') {
                // Supply a shared ID in place of Electron's generated UUID.
                assert.deepEqual(edit.parent, []);
                assert.equal(group.presets.length, 0);
                const preset = new Preset();
                preset.updatePresets(tree);
                preset.setPresetName(edit.name);
                preset.uniqueId = edit.id;
                group.presets.push(preset);
                group.setCurrentPresetUniqueId(edit.id);
                group.setCurrentPresetModified(false);
              } else if (edit.kind === 'update') {
                group.findPresetByUniqueId(edit.id).updatePresets(tree);
                group.setCurrentPresetModified(false);
              } else {
                assert.equal(edit.kind, 'synchronize');
                group.synchronizePresets(tree);
              }
              break;
            }
            case 'setGrid':
              instr.setBsbGridSettings({
                enabled: change.style !== 'NONE',
                gridStyle: change.style,
                width: change.width,
                height: change.height,
                snapEnabled: change.snap,
              });
              break;
            case 'moveWidgets':
              for (const { widget, x, y } of change.positions) {
                const node = tree.findWidgetById(widget);
                node.x = x;
                node.y = y;
              }
              break;
            case 'resizeFrom':
              instr.updateWidgetProperties(change.widget, {
                knobWidth: change.width,
                x: change.x,
                y: change.y,
              });
              break;
            case 'resize':
              instr.updateWidgetProperties(change.widget, { knobWidth: change.width });
              break;
            case 'setProperty':
              instr.updateWidgetProperties(change.widget, {
                [change.property.type]: change.property.value,
              });
              break;
            case 'removeWidgets':
              for (const id of change.widgets) assert.ok(instr.removeWidget(id));
              break;
            case 'dropdownItem':
              editDropdownItems(instr, change);
              break;
            case 'lineDefinition':
              editLines(instr, change);
              break;
            case 'selectItem': {
              const items = tree.findWidgetById(change.widget).dropdownItems;
              instr.updateWidgetProperties(change.widget, {
                selectedIndex: items.findIndex((item) => item.uniqueId === change.item),
              });
              // A performance choice marks the recalled preset as changed.
              instr.getPresetGroup().setCurrentPresetModified(true);
              break;
            }
            default:
              assert.fail('Unknown designer fixture operation');
          }
          break;
        }
        case 'replaceWithGeneric':
          arrangement.replaceInstrument(target.arrangementId, new GenericInstrument());
          break;
        case 'importInstrument': {
          const result = reference.readResourceXml('instrument', op.xml, {
            kind: 'instrument',
            label: 'test.binstr',
          });
          assert.equal(result.ok, !reject);
          if (reject) break;
          const anchor = arrangement.getArrangement().indexOf(aliases.get(op.insertAfter));
          assert.ok(anchor >= 0);
          arrangement.addInstrumentAtIndex(result.value, anchor + 1);
          aliases.set(remember, arrangement.getArrangement()[anchor + 1]);
          break;
        }
        case 'convertGenericToBsb': {
          // Match Electron's snapshot-mixer-orchestra.ts conversion using live data classes.
          const current = target.instr;
          if (reject) {
            assert.ok(current instanceof BlueSynthBuilder);
            break;
          }
          assert.ok(current instanceof GenericInstrument);
          const next = new BlueSynthBuilder();
          next.setName(current.getName());
          next.setComment(current.getComment());
          next.setGlobalOrc(current.getGlobalOrc());
          next.setGlobalSco(current.getGlobalSco());
          next.setInstrumentText(current.getText());
          next.setOpcodeList(current.getOpcodeList());
          assert.ok(arrangement.replaceInstrument(target.arrangementId, next));
          break;
        }
        case 'addJavaScript':
        case 'addPython':
        case 'addBsb':
        case 'add': {
          const id = arrangement.getNextInstrumentId();
          const Type = {
            add: GenericInstrument,
            addBsb: BlueSynthBuilder,
            addPython: PythonInstrument,
            addJavaScript: JavaScriptInstrument,
          }[op.type];
          arrangement.addInstrument(new Type());
          aliases.set(
            remember,
            arrangement.getArrangement().find((a) => a.arrangementId === id),
          );
          break;
        }
        case 'rename':
          renamed = { id: target.arrangementId, from: target.instr.getName(), to: op.name };
          target.instr.setName(op.name);
          break;
        case 'renumber': {
          // Electron moves the channel and names it after the new ID. GPUI keeps
          // a name that differs from the old ID.
          const channel = project
            .getMixer()
            .getAllSourceChannels()
            .find((c) => c.getAssociation() === target.arrangementId);
          const kept = channel?.getName() === target.arrangementId ? undefined : channel?.getName();
          appModule(editor).applyProjectDocumentPatch(project, {
            orchestra: {
              type: 'updateAssignment',
              assignmentId: target.arrangementId,
              nextAssignmentId: op.id,
            },
          });
          if (kept !== undefined) channel.setName(kept);
          break;
        }
        case 'setEnabled':
          assert.equal(
            arrangement.updateAssignment(target.arrangementId, { enabled: op.enabled }),
            outcome !== null,
          );
          break;
        case 'paste': {
          const index = arrangement.getArrangement().indexOf(aliases.get(op.insertAfter));
          assert.ok(index >= 0);
          const id = arrangement.addInstrumentAtIndex(
            aliases.get(copy).instr.deepCopy(),
            index + 1,
            pasteId,
          );
          aliases.set(
            remember,
            arrangement.getArrangement().find((a) => a.arrangementId === id),
          );
          break;
        }
        case 'remove':
          assert.equal(arrangement.removeInstrumentById(target.arrangementId), target.instr);
          break;
        default:
          assert.fail('Unknown arrangement fixture edit ' + op.type);
      }
    }
    if (followed) followMixer(project, known, renamed, followed);
    const current = snapshot(project);
    assert.equal(current.xml !== prior, outcome !== null);
    return { ...current, outcome: edit ? 'text' : outcome };
  });
  const reopened = snapshot(load(snapshots.at(-1).xml));
  const { outcome: _outcome, ...final } = snapshots.at(-1);
  assert.deepEqual(reopened, final);
  return {
    report: { ok: input.ok, diagnostics: input.diagnostics },
    arrangement: { before, steps: snapshots, reopened, diagnostics: [] },
  };
}
