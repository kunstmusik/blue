import { prepareExchange, returnEdit, reviewedExamples } from './bundled-exchange.mjs';
import { withHeapDraws } from './jmask.mjs';
import {
  moveRangeWithAnchors,
  scaleRangeWithAnchors,
} from '../../packages/blue-app/src/shared/automation-range-math.ts';
import { machineCases, patternMachineReference } from './machines10.mjs';
import { eventCases } from './events9.mjs';
import { trackerCases } from './tracker9.mjs';
import { lineCases } from './lines9.mjs';
import { objectCases } from './objects7.mjs';
import { widgetCases, repairedWidgetXml } from './widgets7.mjs';
import { processorCases7 } from './processors7.mjs';
import { panningCases } from './panning.mjs';
import { processorAliasCases } from './processor-aliases.mjs';
import { unitCases } from './unit.mjs';
import { payloadCases } from './payload.mjs';
import { polyCases } from './poly.mjs';
import { historicalCases } from './historical.mjs';
import { selectProjects } from './selection.mjs';
import { projectCases4 } from './project4.mjs';
import { scratchPadCases, scratchPadReference } from './scratch-pad.mjs';
import { blueLiveCases, blueLiveReference } from './blue-live.mjs';
import { markerCases, markerReference } from './markers18.mjs';
import { projectOpcodeCases, projectOpcodeReference } from './project-opcodes.mjs';
import { placementCases, placementReference } from './placement19.mjs';
import { authoringReference, structureCases, structureReference } from './structure20.mjs';
import { layerCases, layerReference } from './layers21.mjs';
import { selectionEditCases, selectionReference } from './selections22.mjs';
import { objectPropertyCases, objectPropertiesReference } from './object-properties23.mjs';
import { patternGridCases, patternGridReference, verifyPatternGrid } from './pattern-grid24.mjs';
import {
  clipRollReference,
  pianoRollCases,
  pianoRollReference,
  verifyPianoRoll,
} from './piano-roll27.mjs';
import { blueX7Cases } from './blue-x7.mjs';
// Host-side oracle only. Each implementation receives the same XML and edit.
import {
  runtimeNames,
  playbackCases,
  playback,
  playbackReference,
  runtimeReference,
  scheduledScoreReference,
} from './playback4.mjs';
import {
  automationPlaybackCases,
  automationPlaybackReference,
  verifyAutomationPlayback,
} from './automation-playback.mjs';
import { meterCases, meterReference, prepareMeterFixture } from './meters63.mjs';
import { scoreCases } from './score4.mjs';
import { preparedTrackCases, preparedTrackReference } from './prepared-track.mjs';
import {
  clipsReference,
  generatedLauncherReference,
  launcherExampleCases,
  launcherObjectCases,
  launcherReference,
  launcherScoreReference,
} from './clips.mjs';
import { scoreTimingCases, scoreTimingReference } from './score-timing.mjs';
import { orchestraCases } from './orchestra4.mjs';
import { javaAutomationCases } from './java-automation.mjs';
import { arrangementCases, arrangementReference } from './arrangement41.mjs';
import { trackInstrumentCases } from './track-instruments.mjs';
import { mixerCases, mixerReference, verifyMixer } from './mixer52.mjs';
import { compilePair } from './exercise.mjs';
import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { referenceRequire } from './reference-build.mjs';
const { appendFtgenTableNumbers } = referenceRequire('blue-data/csd-parameter-score.js');
const { ItemList } = referenceRequire('sound-objects/jmask/generators.js');
const {
  Tables,
  readProjectXml,
  AudioClip,
  FrozenSoundObject,
  Instance,
  GenericScore,
  GenericInstrument,
  BlueSynthBuilder,
  BlueX7,
  PythonInstrument,
  JavaScriptInstrument,
  PolyObject,
  PianoRoll,
  PatternObject,
  TrackLayerGroup,
  PatternsLayerGroup,
  beatsToDuration,
  mapMidiTrigger,
  Scale,
} = referenceRequire('index.js');

const sparse = readFileSync(new URL('../fixtures/sine.blue', import.meta.url), 'utf8');
const edit = { title: 'Rust & Blue', scoreText: 'i1 0 2 660 0.25' };

function instrumentReference(project) {
  const source = (instr) =>
    instr instanceof GenericInstrument ||
    instr instanceof PythonInstrument ||
    instr instanceof JavaScriptInstrument;
  return project
    .getArrangement()
    .getArrangement()
    .map(({ arrangementId, instr, enabled }) => ({
      arrangementId,
      enabled,
      name: instr.getName(),
      kind: instr.saveAsXML().getAttribute('type'),
      text:
        instr instanceof BlueX7
          ? instr.getCsoundPostCode()
          : instr instanceof BlueSynthBuilder
            ? instr.getInstrumentText()
            : source(instr)
              ? instr.getText()
              : null,
      ...(instr instanceof BlueSynthBuilder ? { alwaysOn: instr.getAlwaysOnInstrumentText() } : {}),
      comment:
        instr instanceof BlueX7 || source(instr) || instr instanceof BlueSynthBuilder
          ? instr.getComment()
          : null,
      globalOrc: source(instr) || instr instanceof BlueSynthBuilder ? instr.getGlobalOrc() : null,
      globalSco: source(instr) || instr instanceof BlueSynthBuilder ? instr.getGlobalSco() : null,
      udoCode:
        source(instr) || instr instanceof BlueSynthBuilder
          ? instr.getOpcodeList().toString()
          : null,
    }));
}

const timelineKinds = Object.entries({
  GenericScore,
  PolyObject,
  PianoRoll,
  PatternObject,
  FrozenSoundObject,
  Instance,
});
function timelineReference(score) {
  const context = score.getTimeContext();
  const targets = [];
  function object(item) {
    const name = item.getName();
    const generic = item instanceof GenericScore;
    const container = item instanceof PolyObject;
    const kind = timelineKinds.find(([, type]) => item instanceof type)?.[0];
    assert.ok(kind);
    return {
      name,
      kind: 'blue.soundObject.' + kind,
      startBeat: item.getStartTime().toBeats(context),
      durationBeats: item.getSubjectiveDuration().toBeats(context),
      color: item.getBackgroundColor() | 0,
      target: generic ? targets.push({ name, text: item.getScoreText() }) - 1 : null,
      layers: container ? layers(item) : [],
    };
  }
  function layers(group) {
    return Array.from(group, (layer) => {
      const items =
        group instanceof PatternsLayerGroup ? [layer.getSoundObject()] : Array.from(layer);
      const objects = items.filter((item) => !(item instanceof AudioClip)).map(object);
      return {
        name: layer.getName(),
        muted: layer.isMuted(),
        solo: layer.isSolo(),
        audioClipCount: items.length - objects.length,
        objects,
      };
    });
  }
  const groups = Array.from(score, (group) => ({
    name: group.getName(),
    kind:
      group instanceof TrackLayerGroup
        ? 'tracks'
        : group instanceof PatternsLayerGroup
          ? 'patterns'
          : 'poly',
    layers: layers(group),
  }));
  return { groups, targets };
}

function verifyTimeline({ groups, targets }, reference, label) {
  const ids = targets.map((t) => t.id);
  assert.ok(
    ids.every((id) => typeof id === 'string' && id.length),
    label,
  );
  assert.equal(new Set(ids).size, ids.length, label);
  function normalize(layers) {
    for (const layer of layers) {
      for (const object of layer.objects) {
        if (object.target !== null) object.target = ids.indexOf(object.target);
        normalize(object.layers);
      }
    }
  }
  for (const group of groups) normalize(group.layers);
  assert.deepEqual(
    targets.map(({ name, text }) => ({ name, text })),
    reference.targets,
    label + ' score targets',
  );
  assert.deepEqual(groups, reference.groups, label + ' timeline');
}

function parameters(project, master = project.getMixer().getMaster()) {
  return [
    master.getLevelParameter(),
    master.getPanParameter(),
    master.getPanWidthParameter(),
    master.getDualPanLeftParameter(),
    master.getDualPanRightParameter(),
  ];
}
function applyReferenceAutomationPointStep(parameter, op) {
  const points = parameter.getPoints();
  const clampSnap = (value) => {
    const min = parameter.getMinimum();
    const max = parameter.getMaximum();
    const step = parameter.getResolution();
    const clamped = Math.min(max, Math.max(min, value));
    if (!(step > 0 && Number.isFinite(step))) return clamped;
    return Math.min(max, min + Math.round((clamped - min) / step) * step);
  };
  switch (op.type) {
    case 'insertPoint':
      parameter.addPoint(op.time, clampSnap(op.value));
      return;
    case 'movePoint':
      points[op.index] = { time: op.time, value: clampSnap(op.value) };
      break;
    case 'deletePoint':
      points.splice(op.index, 1);
      break;
    case 'moveRange':
      parameter.setPoints(moveRangeWithAnchors(points, op.start, op.end, op.delta));
      return;
    case 'scaleRange':
      parameter.setPoints(scaleRangeWithAnchors(points, op.start, op.end, op.anchor, op.factor));
      return;
    case 'shiftRangeValues':
      for (const point of points) {
        if (point.time >= op.start && point.time <= op.end)
          point.value = clampSnap(point.value + op.delta);
      }
      break;
    default:
      assert.fail('Unexpected reference point edit ' + op.type);
  }
  parameter.setPoints(points);
}

function load(xml, warnings = []) {
  const result = readProjectXml(xml, { kind: 'project', label: 'saved.blue' });
  assert.deepEqual(result.diagnostics, warnings);
  assert.ok(result.ok);
  return result.value;
}
function inspect(project) {
  const arrangement = project.getArrangement();
  const first = arrangement.size() ? arrangement.getInstrument(0) : null;
  return {
    title: project.getProjectProperties().title,
    scoreText: project.getScore()[0][0][0].getScoreText(),
    instrumentText: first ? (first.getInstrumentText?.() ?? first.getText()) : null,
    arrangementId: arrangement.size() ? arrangement.getInstrumentId(0) : null,
    parameterIds: parameters(project).map((p) => p.getUniqueId()),
  };
}
function assignIds(project, prefix) {
  parameters(project).forEach((p, index) => p.setUniqueId(prefix + '-' + index));
}

// The sparse fixture omits the mixer. Freeze IDs for one independent TypeScript
// save, then exercise both preservation and fresh allocation. No XML redaction.
const first = load(sparse);
assert.equal(
  new Set([...inspect(first).parameterIds, ...inspect(load(sparse)).parameterIds]).size,
  10,
);
assignIds(first, 'fixture-master');
const canonical = first.saveToString();
assert.equal(load(canonical).saveToString(), canonical);

export function projectSuite(matches, prefixes = new Map()) {
  const cases = [];
  const expected = [];
  const selected = selectProjects(fixtures, matches);
  for (const { name, xml, options, subset } of selected) {
    if (subset) {
      cases.push({ name, xml, edit, prefix: prefixes.get(name) ?? randomUUID() });
      expected.push(null);
    } else if (options?.launcher) {
      const { generated, ...rest } = options;
      cases.push({ name, xml, prefix: prefixes.get(name) ?? randomUUID(), edit: {}, ...rest });
      expected.push({
        report: { ok: true, diagnostics: [] },
        launcher: (generated ? generatedLauncherReference : launcherReference)(load(xml)),
        ...(options.launcherScore && { launcherScore: launcherScoreReference(load(xml)) }),
      });
    } else if (options?.preparedTrackMedia) {
      cases.push({ name, xml, prefix: prefixes.get(name) ?? randomUUID(), edit: {}, ...options });
      expected.push({
        report: { ok: true, diagnostics: [] },
        preparedTrack: preparedTrackReference(load(xml), options.preparedTrackMedia),
      });
    } else if (options?.scheduledScoreMoves || options?.scheduledScoreFallback) {
      const p = load(xml);
      const report = { ok: true, diagnostics: [] };
      cases.push({ name, xml, prefix: prefixes.get(name) ?? randomUUID(), edit: {}, ...options });
      if (options.scheduledScoreFallback) {
        assert.ok(p.toRealtimePlaybackCSD().csdText);
        expected.push({ report, scheduledScore: { ordinary: true } });
      } else {
        expected.push({
          report,
          scheduledScore: scheduledScoreReference(p, options.scheduledScoreMoves),
        });
      }
    } else if (options?.authoringSteps) {
      const { authoringSteps } = options;
      const prefix = prefixes.get(name) ?? randomUUID();
      const project = load(xml);
      if (!xml.includes('<mixer')) assignIds(project, prefix);
      cases.push({ name, xml, edit: {}, prefix, authoringSteps });
      expected.push({
        report: { ok: true, diagnostics: [] },
        authoring: authoringReference(project, authoringSteps, load, timelineReference),
      });
    } else if (options?.patternGridSteps) {
      cases.push({
        name,
        xml,
        edit: {},
        prefix: prefixes.get(name) ?? randomUUID(),
        patternGridSteps: options.patternGridSteps,
        patternSourceRow: options.patternSourceRow,
      });
      expected.push(
        patternGridReference(name, xml, options.patternGridSteps, options.patternSourceRow),
      );
    } else if (options?.clipRollMove) {
      const { clipRollMove } = options;
      cases.push({ name, xml, edit: {}, prefix: prefixes.get(name) ?? randomUUID(), clipRollMove });
      expected.push(clipRollReference(name, xml, clipRollMove));
    } else if (options?.pianoRollSteps) {
      cases.push({
        name,
        xml,
        edit: {},
        prefix: prefixes.get(name) ?? randomUUID(),
        pianoRollSteps: options.pianoRollSteps,
        patternSourceRow: options.patternSourceRow,
      });
      expected.push(
        pianoRollReference(name, xml, options.pianoRollSteps, options.patternSourceRow),
      );
    } else if (options?.arrangementSteps) {
      const { arrangementSteps } = options;
      cases.push({
        name,
        xml,
        edit: {},
        prefix: prefixes.get(name) ?? randomUUID(),
        arrangementSteps,
      });
      expected.push(arrangementReference(name, xml, arrangementSteps, instrumentReference, load));
    } else if (options?.clipsSteps) {
      const { clipsSteps } = options;
      const prefix = prefixes.get(name) ?? randomUUID();
      const project = load(xml);
      if (!xml.includes('<mixer')) assignIds(project, prefix);
      cases.push({ name, xml, edit: {}, prefix, clipsSteps });
      expected.push({
        report: { ok: true, diagnostics: [] },
        clips: clipsReference(project, clipsSteps, load),
      });
    } else if (options?.scoreTimingSteps) {
      const { scoreTimingSteps } = options;
      const prefix = prefixes.get(name) ?? randomUUID();
      const project = load(xml);
      assignIds(project, prefix);
      cases.push({ name, xml, edit: {}, prefix, scoreTimingSteps });
      expected.push({
        report: { ok: true, diagnostics: [] },
        scoreTiming: scoreTimingReference(project, scoreTimingSteps, load),
      });
    } else if (options?.blueLiveCase) {
      const { blueLiveCase } = options;
      const project = load(xml);
      const prefix = prefixes.get(name) ?? randomUUID();
      if (!xml.includes('<mixer')) assignIds(project, prefix);
      cases.push({ name, xml, edit: {}, prefix, blueLiveCase });
      expected.push({
        report: { ok: true, diagnostics: [] },
        live: blueLiveReference(project, blueLiveCase),
      });
    } else if (options?.scratchPadEdits) {
      const { scratchPadEdits } = options;
      const prefix = prefixes.get(name) ?? randomUUID();
      const project = load(xml);
      if (!xml.includes('<mixer')) assignIds(project, prefix);
      cases.push({ name, xml, edit: {}, prefix, scratchPadEdits });
      expected.push({
        report: { ok: true, diagnostics: [] },
        scratchPad: scratchPadReference(project, scratchPadEdits, load),
      });
    } else if (options?.midiInputSteps) {
      const { midiInputSteps } = options;
      const prefix = prefixes.get(name) ?? randomUUID();
      const project = load(xml);
      cases.push({ name, xml, edit: {}, prefix, midiInputSteps });
      expected.push({
        report: { ok: true, diagnostics: [] },
        midiInput: midiInputReference(project, midiInputSteps),
      });
    } else if (options?.projectCode || options?.projectProperties) {
      const { projectCode = [], projectProperties } = options;
      const prefix = prefixes.get(name) ?? randomUUID();
      const project = load(xml);
      assignIds(project, prefix);
      cases.push({ name, xml, edit: {}, prefix, projectCode, projectProperties });
      if (projectProperties) Object.assign(project.getProjectProperties(), projectProperties);
      for (const [field, text] of projectCode) {
        if (field === 'tables') project.getTableSet().setTables(text);
        else if (field === 'globalOrchestra') project.getGlobalOrcSco().setGlobalOrc(text);
        else if (field === 'globalScore') project.getGlobalOrcSco().setGlobalSco(text);
        else throw new Error('Unknown project field ' + field);
      }
      const state = (p) => ({ xml: p.saveToString(), ...compilePair(p, () => p.saveToString()) });
      const projectSource = state(project);
      assert.deepEqual(state(load(projectSource.xml)), projectSource);
      expected.push({ report: { ok: true, diagnostics: [] }, projectSource });
    } else if (options?.projectOpcodeSteps) {
      const { projectOpcodeSteps } = options;
      const prefix = prefixes.get(name) ?? randomUUID();
      const project = load(xml);
      assignIds(project, prefix);
      cases.push({ name, xml, edit: {}, prefix, projectOpcodeSteps });
      expected.push({
        report: { ok: true, diagnostics: [] },
        projectOpcodes: projectOpcodeReference(project, projectOpcodeSteps, load),
      });
    } else if (options?.meters) {
      const saved = prepareMeterFixture(load(xml), options.meters);
      const p = load(saved);
      assert.equal(p.saveToString(), saved, name + ' canonical fixture');
      cases.push({
        name,
        xml: saved,
        edit: {},
        prefix: prefixes.get(name) ?? randomUUID(),
        meters: true,
      });
      expected.push({
        report: { ok: true, diagnostics: [] },
        meters: meterReference(p, options.meters, playback),
      });
    } else if (options?.automationPlayback) {
      const project = load(xml);
      const mixer = project.getMixer();
      const channels = [
        ...mixer.getAllSourceChannels(),
        ...mixer.getSubChannels(),
        mixer.getMaster(),
      ];
      for (const [i, channel] of channels.entries())
        parameters(project, channel).forEach((parameter, j) => {
          if (parameter.getUniqueId() !== 'study-gain') parameter.setUniqueId(`pass-${i}-${j}`);
        });
      const saved = project.saveToString();
      const { request, expected: pass } = automationPlaybackReference(
        load(saved),
        options.automationPlayback,
      );
      cases.push({
        name,
        xml: saved,
        edit: {},
        prefix: prefixes.get(name) ?? randomUUID(),
        automationPlayback: request,
      });
      expected.push({ report: { ok: true, diagnostics: [] }, automationPlayback: pass });
    } else if (options?.automation) {
      cases.push({
        name,
        xml,
        edit: {},
        prefix: prefixes.get(name) ?? randomUUID(),
        automation: true,
        automationPointSteps: options.automationPointSteps,
        automationJoint: options.automationJoint,
      });
      const p = load(xml);
      const parameter = p.getMixer().getMaster().getLevelParameter();
      const state = () => {
        const saved = p.saveToString();
        const pair = compilePair(p, () => p.saveToString());
        const again = load(saved);
        assert.deepEqual(
          compilePair(again, () => again.saveToString()),
          pair,
        );
        return { xml: saved, ...pair };
      };
      const before = state();
      parameter.setAutomationEnabled(true);
      parameter.setLineColor(0x20dd00);
      const list = p.getScore()[0][0].getAutomationParameters();
      list.addParameterId(parameter.getUniqueId());
      list.setSelectedParameter(parameter.getUniqueId());
      const after = state();
      assert.notEqual(before.toDiskCSD, after.toDiskCSD);
      const automation = [before, after];
      for (const step of options.automationPointSteps ?? []) {
        applyReferenceAutomationPointStep(parameter, step);
        automation.push(state());
      }
      if (options.automationJoint) {
        const score = p.getScore();
        const phrase = score[0][0][0];
        const duration = phrase.getSubjectiveDuration();
        const context = score.getTimeContext();
        const end = duration.toBeats(context);
        parameter.setPoints(scaleRangeWithAnchors(parameter.getPoints(), 0, end, 0, 0.5));
        phrase.setSubjectiveDuration(beatsToDuration(end * 0.5, duration.getTimeBase(), context));
        automation.push(state());
      }
      expected.push({ report: { ok: true, diagnostics: [] }, automation });
    } else if (options?.mixerSteps) {
      const { mixerSteps } = options;
      cases.push({
        name,
        xml,
        edit: {},
        prefix: prefixes.get(name) ?? randomUUID(),
        mixerSteps,
      });
      expected.push(mixerReference(name, xml, mixerSteps, load));
    } else if (options?.exchange) {
      const { before, change, arrangementSteps, verifyExchange } = prepareExchange(
        options.exchange,
        readProjectXml,
        compilePair,
      );
      if (arrangementSteps) {
        const prefix = prefixes.get(name) ?? randomUUID();
        cases.push({ name, xml: before, edit: {}, prefix, arrangementSteps });
        const diagnostics = readProjectXml(before, {
          kind: 'project',
          label: 'saved.blue',
        }).diagnostics;
        const reference = arrangementReference(
          name,
          before,
          arrangementSteps,
          instrumentReference,
          (xml) => load(xml, diagnostics),
        );
        reference.arrangement.diagnostics = diagnostics;
        expected.push({ ...reference, verifyExchange });
      } else evaluate(name, before, { change, verifyExchange });
    } else evaluate(name, xml, options);
  }
  return {
    cases,
    setup,
    matched: selected.filter((f) => matches(f.family, f.name)).length,
    verifyProjects: (host, results) => verifyProjects(host, results, cases, expected),
    async verifyReturns(host, results, run) {
      const edits = cases.flatMap((fixture, index) =>
        expected[index]?.verifyExchange
          ? [returnEdit(fixture, results[index], load, compilePair, instrumentReference)]
          : [],
      );
      if (!edits.length) return;
      const actual = await run(edits.map((edit) => edit.fixture));
      assert.equal(actual.length, edits.length, host);
      edits.forEach((edit, i) => edit.verify(actual[i]));
      console.log(host + ' passed ' + edits.length + ' TypeScript return edits');
      return new Map(edits.map(({ fixture }, i) => [fixture.name, actual[i]]));
    },
  };

  // Every successful XML fixture also exercises generation unless the case
  // explicitly covers a wider XML-only domain.
  function evaluate(
    name,
    xml,
    {
      reject = false,
      nested = false,
      timeline = false,
      instrumentText,
      change = edit,
      missingId,
      missingLiveId = false,
      legacyX7,
      retainedX7Ids = [],
      requiresHost = false,
      compile = reject || requiresHost ? undefined : 'both',
      markerEdits,
      placementEdits,
      structureStart,
      layerSteps,
      selectionCase,
      objectPropertySteps,
      csdIncludes = [],
      selectorLiteral,
      controlledHeap = false,
      patternOracle,
      historicalFullScale,
      verifyExchange,
      repairedWidget,
    } = {},
  ) {
    if (
      !['sparse', 'fresh sparse', 'canonical', 'empty text', 'invalid note', 'recovery'].includes(
        name,
      )
    ) {
      assert.ok(xml !== sparse && xml !== canonical, 'Fixture was unchanged for ' + name);
    }
    const prefix = prefixes.get(name) ?? 'param-' + randomUUID();
    const source = { kind: 'project', label: name };
    let report = readProjectXml(xml, source);
    if (historicalFullScale) {
      const { tsBody, expected } = historicalFullScale;
      if (tsBody === null) {
        assert.equal(report.ok, false, name);
        assert.equal(report.diagnostics.at(-1).code, 'conflict', name);
      } else {
        assert.equal(report.ok, true, name);
        assert.equal(report.value.getGlobalOrcSco().getGlobalOrc(), tsBody, name);
        const props = report.value.getProjectProperties();
        assert.deepEqual(
          [props.useZeroDbFS, props.diskUseZeroDbFS, props.zeroDbFS, props.diskZeroDbFS],
          [true, true, '2', '2'],
          name,
        );
      }
      report = readProjectXml(expected, source);
    }
    assert.equal(report.ok, !reject, name + ' ' + JSON.stringify(report.diagnostics));
    const playback = !verifyExchange && !!compile && compile !== 'invalidEdit';
    const runtime = runtimeNames.has(name);
    const profiles = (p) => ({
      ...(playback && playbackReference(p)),
      ...(runtime && runtimeReference(p)),
    });
    cases.push({
      name,
      xml,
      prefix,
      edit: change,
      instrumentText,
      nested,
      timeline,
      compile: compile || null,
      playback,
      runtime,
      requiresHost,
      markerEdits,
      placementEdits,
      structureStart,
      layerSteps,
      selectionCase,
      objectPropertySteps,
    });
    const result = { report: { ok: report.ok, diagnostics: report.diagnostics }, verifyExchange };
    if (report.ok) {
      const p = report.value;
      if (timeline) result.timeline = timelineReference(p.getScore());
      if (!xml.includes('<mixer')) assignIds(p, prefix);
      if (missingLiveId) {
        // Supply the same fresh identity for this historical object on both hosts.
        p.getLiveData().getLiveObjectBins().getLiveObject(0, 0).setUniqueId('live-1');
      }
      if (missingId !== undefined) parameters(p)[missingId].setUniqueId(prefix + '-' + missingId);
      if (legacyX7 !== undefined) {
        const voice = p.getArrangement().getInstrument(legacyX7);
        voice.getParameters().forEach((param, i) => {
          if (!retainedX7Ids.includes(i))
            param.setUniqueId(prefix + '-instrument-' + legacyX7 + '-x7-' + i);
        });
      }
      const tables = new Tables(p.getTableSet());
      appendFtgenTableNumbers(p.getGlobalOrcSco().getGlobalOrc(), tables);
      result.tables = Array.from({ length: 4 }, () => tables.getOpenFTableNumber());
      result.before = p.saveToString();
      // Only persistent historical metadata should warn on a canonical reload.
      result.reopen = readProjectXml(result.before, {
        kind: 'project',
        label: 'saved.blue',
      }).diagnostics;
      for (const d of result.reopen)
        assert.ok(
          [
            'P-TIME-STATE-HISTORICAL-RULER',
            'SL-TRACKER-OBJECTIVE-DURATION',
            'SL-TRACKER-CELL-COUNT',
          ].includes(d.code),
          name + ' ' + d.code,
        );
      if (controlledHeap) {
        const list = new ItemList();
        list.listType = 3;
        list.listItems = [7, 3, 6];
        list.initialize(3);
        const actual = withHeapDraws(() => Array.from({ length: 6 }, () => list.getValue(0, null)));
        // Independently calculated Fisher–Yates permutations for these draws.
        assert.deepEqual(actual, [7, 6, 3, 3, 7, 6], name + ' exact heap order');
      }
      const referenceCompile = (project, save, invalid, referenceProfiles) => {
        if (patternOracle) {
          return patternMachineReference(patternOracle, project, load, (source) =>
            compilePair(source, () => source.saveToString(), invalid, referenceProfiles),
          );
        }
        if (selectorLiteral !== undefined) {
          // Electron emits an unquoted bare filename here. Csound treats it
          // as a variable. Assert the precise reference bug and allow only
          // the two quotes required by the valid Rust comparison.
          assert.ok(['old.wav', 'new.wav'].includes(selectorLiteral));
          const bare = 'kDiff strcmpk ' + selectorLiteral + ', "new.wav"';
          const quoted = 'kDiff strcmpk "' + selectorLiteral + '", "new.wav"';
          const quoteSelector = (csd) => {
            assert.equal(csd.split('\n').filter((line) => line === bare).length, 1);
            return csd.replace('\n' + bare + '\n', '\n' + quoted + '\n');
          };
          const outputs = compilePair(project, save, invalid, referenceProfiles);
          for (const method of ['toCSD', 'toDiskCSD'])
            outputs[method] = quoteSelector(outputs[method]);
          for (const profile of [outputs.realtimePlayback, outputs.blueLive])
            profile.csdText = quoteSelector(profile.csdText);
          return outputs;
        }
        if (!controlledHeap) return compilePair(project, save, invalid, referenceProfiles);
        const controlled = new Proxy(project, {
          get(target, key) {
            if (key === 'toCSD' || key === 'toDiskCSD')
              return () => withHeapDraws(() => target[key]());
            const value = target[key];
            return typeof value === 'function' ? value.bind(target) : value;
          },
        });
        return compilePair(
          controlled,
          save,
          invalid,
          referenceProfiles && (() => withHeapDraws(() => referenceProfiles(project))),
        );
      };
      result.csd = [];
      if (compile) {
        const initial = referenceCompile(p, () => p.saveToString(), false, profiles);
        for (const method of ['toCSD', 'toDiskCSD']) {
          for (const line of csdIncludes)
            assert.ok(initial[method].split('\n').includes(line), name + ' ' + method + ' ' + line);
        }
        const reloaded = load(result.before, result.reopen);
        assert.deepEqual(
          referenceCompile(reloaded, () => reloaded.saveToString(), false, profiles),
          initial,
          name,
        );
        result.csd.push(initial, initial);
      }
      p.getProjectProperties().title = change.title;
      const layer = p.getScore()[0][0];
      const target = nested ? layer[1][0][0] : layer[0];
      if (nested) {
        assert.equal(target.getName(), layer[0].getName());
        assert.notEqual(target.getScoreText(), layer[0].getScoreText());
      }
      if (instrumentText !== undefined) {
        result.instruments = instrumentReference(p);
        assert.equal(result.instruments[0].name, result.instruments[1].name);
        p.getArrangement().getInstrument(1).setText(instrumentText);
        result.updated = instrumentReference(p);
      }
      target.setScoreText(change.scoreText);
      result.edited = p.saveToString();
      result.view = inspect(p);
      const saved = load(result.edited, result.reopen);
      assert.equal(saved.saveToString(), result.edited, name);
      if (compile) {
        const invalid = compile === 'invalidEdit';
        const after = referenceCompile(p, () => p.saveToString(), invalid, profiles);
        assert.deepEqual(
          referenceCompile(saved, () => saved.saveToString(), invalid, profiles),
          after,
          name,
        );
        result.csd.push(after, after);
        if (markerEdits) {
          result.markers = markerReference(saved, markerEdits, after, (text) =>
            load(text, result.reopen),
          );
        }
        if (placementEdits) {
          result.placements = placementReference(
            saved,
            placementEdits,
            after,
            (text) => load(text, result.reopen),
            timelineReference,
          );
        }
        if (structureStart !== undefined) {
          result.structure = structureReference(
            saved,
            structureStart,
            (text) => load(text, result.reopen),
            timelineReference,
          );
        }
        if (layerSteps) {
          result.layers = layerReference(
            saved,
            layerSteps,
            (text) => load(text, result.reopen),
            timelineReference,
          );
        }
        if (selectionCase) {
          result.selection = selectionReference(
            saved,
            selectionCase,
            (text) => load(text, result.reopen),
            timelineReference,
          );
        }
        if (objectPropertySteps) {
          result.objectProperties = objectPropertiesReference(
            saved,
            objectPropertySteps,
            (text) => load(text, result.reopen),
            timelineReference,
          );
        }
        if (instrumentText !== undefined) {
          for (const csd of [after.toCSD, after.toDiskCSD]) {
            assert.match(csd, /aTone oscili p5, p4/);
            assert.match(csd, /^i7\t0\.0\t2\t660\t0\.25$/m);
          }
        }
        if (nested) {
          for (const csd of [after.toCSD, after.toDiskCSD]) {
            assert.match(csd, /^i1\t0\.0\t2\t440\t0\.2$/m);
            assert.match(csd, /^i1\t2\.0\t2\t660\t0\.25$/m);
          }
        }
        if (name === 'sparse' || name === 'canonical') {
          for (const pair of result.csd) {
            assert.match(pair.toCSD, /^ksmps=64$/m);
            assert.match(pair.toDiskCSD, /^ksmps=1$/m);
          }
          for (const text of [after.toCSD, after.toDiskCSD]) {
            assert.match(text, /^i1\t0\.0\t2\t660\t0\.25$/m);
            assert.match(text, /^; "Rust & Blue"$/m);
          }
        }
      }
    }
    if (repairedWidget) {
      result.before = repairedWidgetXml(result.before, report.diagnostics, repairedWidget);
      result.edited = repairedWidgetXml(result.edited, report.diagnostics, repairedWidget);
    }
    expected.push(result);
  }
}

const fixtures = [];
let family = 'project';
function add(name, xml, options) {
  fixtures.push({ name, xml, options, family });
}
function rejectSubset(name, xml) {
  fixtures.push({ name, xml, subset: true, family });
}
function replace(xml, search, replacement) {
  const next = xml.replace(search, replacement);
  assert.notEqual(next, xml, String(search));
  return next;
}
const withTiming = (fields) =>
  replace(sparse, '<score>', '<timeContext>' + fields + '</timeContext><score>');
add('sparse', sparse);
add('canonical', canonical);
add('invalid note', canonical, {
  change: { ...edit, scoreText: 'i1 0' },
  compile: 'invalidEdit',
});
add(
  'distinct realtime and disk settings',
  sparse
    .replace('<ksmps>64', '<ksmps>32')
    .replace('<channels>2', '<channels>1')
    .replace('<zeroDbFS>1', '<zeroDbFS>2')
    .replace('<diskSampleRate>44100', '<diskSampleRate>48000')
    .replace('<diskKsmps>1', '<diskKsmps>8')
    .replace('<diskChannels>2', '<diskChannels>4')
    .replace('<diskZeroDbFS>1', '<diskZeroDbFS>4'),
);
add(
  'global text and tables',
  canonical
    .replace('<tables>', '<tables>f 1 0 16 10 1')
    .replace('<globalOrcSco>\n    <globalOrc>', '<globalOrcSco>\n    <globalOrc>; orchestra')
    .replace('\n    <globalSco>', '\n    <globalSco>; global score'),
);
add(
  'instrument globals and multiple notes',
  canonical
    .replace('<globalOrc>', '<globalOrc>giExample init 3')
    .replace('<globalSco>', '<globalSco>; instrument score')
    .replace('i1 0 2 440 0.2', 'i1 0 1 440 0.2&#10;i1 1 1 550 0.3'),
);
add(
  'scaled and offset phrase',
  sparse
    .replace(/(GenericScore"[\s\S]*?<csoundBeats>)0/, (_, prefix) => prefix + '0.5')
    .replace('<csoundBeats>2', '<csoundBeats>3')
    .replace('i1 0 2 440 0.2', 'i1 0.25 1.25 440 0.2'),
);
add(
  'cropped render window',
  canonical
    .replace('<renderStartTime>0', '<renderStartTime>0.5')
    .replace('<renderEndTime>-1', '<renderEndTime>1.5'),
);
add(
  'disk ignores selected window',
  canonical
    .replace('<diskAlwaysRenderEntireProject>false', '<diskAlwaysRenderEntireProject>true')
    .replace('<renderStartTime>0', '<renderStartTime>0.25')
    .replace('<renderEndTime>-1', '<renderEndTime>1.5')
    .replace('<useZeroDbFS>true', '<useZeroDbFS>false')
    .replace(
      '<globalSco>',
      '<globalSco>; &lt;TOTAL_DUR&gt; &lt;PROCESSING_START&gt; &lt;RENDER_START&gt;',
    ),
);
const ramp = canonical
  .replace('<tempoMap>\n        <enabled>false', '<tempoMap>\n        <enabled>true')
  .replace('tempo="60" curve="CONSTANT"', 'tempo="65" curve="LINEAR"')
  .replace(
    '</tempoMap>',
    '<tempoPoint tempo="125" curve="CONSTANT" beat="8"/><tempoPoint tempo="80" curve="CONSTANT" beat="10"/></tempoMap>',
  )
  .replace('<globalSco>', '<globalSco>; &lt;RENDER_START_ABSOLUTE&gt;');
add('ramp and stepped tempo', ramp);
add(
  'clipped ramp and absolute start',
  ramp
    .replace('<renderStartTime>0', '<renderStartTime>0.25')
    .replace('<renderEndTime>-1', '<renderEndTime>1.5'),
);
add(
  'assignment substitutions and pre and once sections',
  canonical
    .replace('<name>Sine</name>', '<name>Sine&#10;Voice</name>')
    .replace('<instrumentText>', '<instrumentText>; &lt;INSTR_NAME&gt; &lt;INSTR_ID&gt;&#10;')
    .replace(
      '<globalOrc>',
      '<globalOrc>; head&#10;;[pre]{&#10;; init&#10;;}&#10;;[once]{&#10;giTest&lt;INSTR_ID&gt; init 1&#10;;}&#10;;[once]{&#10;giTest&lt;INSTR_ID&gt; init 1&#10;;}',
    )
    .replace('<globalSco>', '<globalSco>; number &lt;INSTR_ID&gt;')
    .replace('<notes>', '<notes>line one&#10;line two'),
);
add('disabled assignment', canonical.replace('isEnabled="true"', 'isEnabled="false"'));
add('muted layer', canonical.replace('muted="false"', 'muted="true"'));
add(
  'carried fields and tied fractional event',
  sparse.replace('i1 0 2 440 0.2', '; intro&#10;i 1.01 0 -1 440 0.20 // tie&#10;i1.02 1 3 220'),
);
for (const [name, mode] of [
  ['repeat classic', 1],
  ['repeat and clip', 3],
]) {
  add(
    name,
    canonical
      .replace('<csoundBeats>2', '<csoundBeats>1.75')
      .replace('<timeBehavior>0</timeBehavior>', '<timeBehavior>' + mode + '</timeBehavior>')
      .replace(/(GenericScore"[\s\S]*?<repeatPoint>)-1.0/, (_, prefix) => prefix + '1')
      .replace('i1 0 2 440 0.2', 'i1 0.5 1 440 0.2&#10;i1 0 0.5 660 0.3'),
  );
}
add('fresh sparse', sparse);
add('missing pan ID', replace(canonical, ' uniqueId="fixture-master-1"', ''), { missingId: 1 });
add(
  'historical score and time aliases',
  sparse
    .replace('2.10.1', '2.10.0_dev')
    .replaceAll('startTime', 'startTimePosition')
    .replaceAll('subjectiveDuration', 'subjectiveDurationTD')
    .replace('<score>i1 0 2 440 0.2</score>', '<scoreText>i1 0 2 440 0.2</scoreText>'),
);
add(
  'legacy Live flags',
  canonical
    .replace('<commandLineEnabled>false</commandLineEnabled>', '')
    .replace('<commandLineOverride>false</commandLineOverride>', ''),
);
add(
  'code and attributes',
  sparse
    .replace('name="Layer 1"', 'name="L&#9;&quot; &amp; &#13;&#10; 🎵"')
    .replace('ifreq = p4', '<![CDATA[  ifreq = p4 ; a < b && b > c]]><!-- split -->&#13;')
    .replace('i1 0 2 440 0.2', '  i1&#9;0 2 440 0.2&#13;&#10;  '),
  { change: { title: '  演奏 <&> 🎻  ', scoreText: '\ti1 0 2 660 0.25 ; <>&\r\n  ' } },
);
add('empty text', canonical, { change: { title: '', scoreText: '' } });
add(
  'current settings and code',
  canonical
    .replace('<tables></tables>', '<tables>f 1 0 16 10 1&#10;</tables>')
    .replace('<globalSco></globalSco>', '<globalSco>  ; &lt;score&gt;&#10;</globalSco>')
    .replace('<scratchText></scratchText>', '<scratchText>  a &amp; b  </scratchText>')
    .replace('<renderStartTime>0', '<renderStartTime>1.25e-7')
    .replace('<renderEndTime>-1', '<renderEndTime>1.5')
    .replace('fixture-master-4', 'id-&quot;5&quot;&amp;')
    .replace('arrangementId="1"', 'arrangementId="voice &amp; one"')
    .replace('<liveCodeText></liveCodeText>', '<liveCodeText>  i1 0 1 220 0.2  </liveCodeText>'),
  { compile: null }, // Preserved IDs with spaces and ampersands are not single Csound labels.
);
add(
  'typed tempo and changed meter',
  canonical
    .replace('tempo="60" curve="CONSTANT"', 'tempo="80" curve="LINEAR"')
    .replace('</tempoMap>', '<tempoPoint tempo="125" curve="CONSTANT" beat="8"/></tempoMap>')
    .replace('<numBeats>4', '<numBeats>7')
    .replace('<beatLength>4', '<beatLength>8'),
);
add(
  'old assignment and media aliases',
  sparse
    .replace('arrangementId="1" isEnabled', 'id="1" enabled')
    .replace(
      '</projectProperties>',
      '<copyToMediaFolderOnImport>false</copyToMediaFolderOnImport></projectProperties>',
    ),
);
add(
  'old root PolyObject, context and score text',
  sparse
    .replace('2.10.1', '2.2.0')
    .replace(
      '  <score>\n',
      '  <timeContext><sampleRate>44100</sampleRate><tempo>70</tempo></timeContext>\n',
    )
    .replace('  </score>\n', '')
    .replace('<score>i1 0 2 440 0.2</score>', '<scoreText>i1 0 2 440 0.2</scoreText>'),
);
add('old root timing', withTiming('<tempo>92.5</tempo>'));
add(
  'same contexts',
  canonical.replace(
    '<arrangement>',
    '<timeContext><smpteFrameRate>24</smpteFrameRate></timeContext><arrangement>',
  ),
);
add(
  'rate transfer',
  withTiming('<sampleRate>48000</sampleRate>').replace('<sampleRate>44100</sampleRate>', ''),
);
add('historical redundant values', withTiming('<sampleRate>44100</sampleRate><ppq>960</ppq>'));
add(
  'score timing warning',
  sparse.replace('<score>', '<score><timeContext><ppq>960</ppq></timeContext>'),
);

const invalid = [
  ['syntax', sparse.replace('</title>', '</broken>')],
  ['wrong root', '<notBlue/>'],
  ['invalid version', sparse.replace('2.10.1', '2.not.a.version')],
  ['unknown attribute', sparse.replace('<title>', '<title extra="yes">')],
  ['unknown nested child', canonical.replace('<scratchText>', '<other/><scratchText>')],
  ['duplicate section', sparse.replace('<score>', '<score/><score>')],
  [
    'duplicate nested field',
    sparse.replace('<instrumentText>', '<name>duplicate</name><instrumentText>'),
  ],
  [
    'conflicting score text',
    sparse.replace('</score>', '</score><scoreText>i1 0 3 880</scoreText>'),
  ],
  [
    'conflicting media copy settings',
    sparse.replace(
      '</projectProperties>',
      '<copyToMediaFolderOnImport>false</copyToMediaFolderOnImport><copyToMediaFileOnImport>true</copyToMediaFileOnImport></projectProperties>',
    ),
  ],
  ['tempo conflict', canonical.replace('<tempoMap>', '<tempo>88</tempo><tempoMap>')],
  ['empty measure', canonical.replace('<numBeats>4', '<numBeats>0')],
  ['inconsistent Live rows', canonical.replace('columns="1" rows="8"', 'columns="1" rows="7"')],
  ['invalid beats', sparse.replace('<csoundBeats>2', '<csoundBeats>2oops')],
  ['nonfinite', canonical.replace('<renderEndTime>-1', '<renderEndTime>1e999')],
  ['invalid boolean', sparse.replace('isEnabled="true"', 'isEnabled="maybe"')],
  ['instrument type', sparse.replace('blue.orchestra.GenericInstrument', 'blue.orchestra.Other')],
  ['score type', sparse.replace('blue.soundObject.GenericScore', 'blue.soundObject.Other')],
  [
    'unresolved instrument',
    sparse.replace('arrangementId="1"', 'arrangementId="1" instrumentId="missing"'),
  ],
  ['conflicting aliases', sparse.replace('arrangementId="1"', 'arrangementId="1" id="2"')],
  [
    'conflicting contexts',
    canonical.replace(
      '<arrangement>',
      '<timeContext><smpteFrameRate>25</smpteFrameRate></timeContext><arrangement>',
    ),
  ],
  [
    'implicit context rate conflict',
    canonical.replace('<arrangement>', '<timeContext/><arrangement>'),
  ],
  ['rate conflict', withTiming('<sampleRate>48000</sampleRate>')],
  ['unsupported ppq', withTiming('<ppq>100</ppq>')],
  [
    'after warning',
    withTiming('<sampleRate>44100</sampleRate>').replace('i1 0 2 440 0.2', '<unknown/>'),
  ],
  ['bad historical number', withTiming('<sampleRate>44k</sampleRate>')],
  [
    'render order',
    canonical
      .replace('<renderStartTime>0', '<renderStartTime>10')
      .replace('<renderEndTime>-1', '<renderEndTime>8'),
  ],
];
for (const [name, xml] of invalid) add(name, xml, { reject: true });

// Rust supports a smaller domain. Never allow an accepted partial save.
const subset = [
  ['duplicate parameter identity', canonical.replace('fixture-master-1', 'fixture-master-0')],
  ['invalid live identity', canonical.replace('<null/>', '<liveObject uniqueId=" "/>')],
  ['unknown parameter child', canonical.replace('<line ', '<extra/><line ')],
  [
    'second instrument',
    canonical.replace('</arrangement>', '<instrumentAssignment/></arrangement>'),
  ],
  [
    'populated library',
    canonical.replace(
      '<soundObjectLibrary/>',
      '<soundObjectLibrary><soundObject/></soundObjectLibrary>',
    ),
  ],
  ['unknown plugin data', canonical.replace('<pluginData/>', '<pluginData><custom/></pluginData>')],
  [
    'activation attempt',
    sparse.replace('blue.soundObject.GenericScore', 'blue.soundObject.JavaScriptObject'),
  ],
];
for (const [name, xml] of subset) rejectSubset(name, xml);
add('historical live object without ID', canonical.replace('<null/>', '<liveObject/>'), {
  missingLiveId: true,
});
for (const exchange of reviewedExamples()) {
  add('bundled exchange ' + exchange.path, exchange.xml, { exchange });
}
historicalCases({ add, sparse });
panningCases({ add, sparse, canonical });
processorAliasCases({ add, canonical, replace });
payloadCases({ add, canonical, replace });
polyCases({ add, sparse, replace });
unitCases({ add, sparse });
family = 'score';
const launcherStudy = readFileSync(
  new URL('../crates/blue-host/tests/fixtures/clips-launcher.blue', import.meta.url),
  'utf8',
);
add('two Track synth launcher cycles', launcherStudy, { launcher: true });
add(
  'cross-group launcher and out-of-order notes',
  launcherStudy
    .replace(
      '<track name="Second"',
      '</tracks></trackLayerGroup><trackLayerGroup uniqueId="other" name="Other"><tracks><track name="Second"',
    )
    .replaceAll('groupId="launcher" trackId="second"', 'groupId="other" trackId="second"')
    .replace('i1 0 3.9 220 0.12', 'i1 2 1 220 0.12\ni1 0 1 330 0.1'),
  { launcher: true },
);
launcherObjectCases({ add, study: launcherStudy });
launcherExampleCases({
  add,
  study: launcherStudy,
  load,
  examples: [
    ['PianoRoll', 'PianoRoll', 'pianoRoll'],
    ['PatternObject', 'PatternObject', 'patternObject'],
  ].map(([name, type, file]) => [
    name,
    type,
    readFileSync(new URL(`../../examples/soundObjects/${file}.blue`, import.meta.url), 'utf8'),
  ]),
});
add(
  'address second nested score',
  readFileSync(new URL('../fixtures/targets.blue', import.meta.url), 'utf8'),
  { nested: true, timeline: true },
);
for (const [category, suites] of Object.entries({
  project: [projectCases4, markerCases, projectOpcodeCases, scratchPadCases],
  score: [
    placementCases,
    structureCases,
    layerCases,
    selectionEditCases,
    objectPropertyCases,
    patternGridCases,
    pianoRollCases,
    scoreCases,
    processorCases7,
    objectCases,
    eventCases,
    trackerCases,
    lineCases,
    machineCases,
  ],
  orchestra: [
    orchestraCases,
    javaAutomationCases,
    arrangementCases,
    widgetCases,
    mixerCases,
    trackInstrumentCases,
  ],
  playback: [
    playbackCases,
    blueLiveCases,
    preparedTrackCases,
    meterCases,
    automationPlaybackCases,
    scoreTimingCases,
  ],
  'blue-x7': [blueX7Cases],
})) {
  family = category;
  for (const register of suites) register({ add, canonical, sparse, replace, rejectSubset });
}
family = 'project';
add('recovery', canonical);
const voice = fixtures.find((f) => f.options?.legacyX7 !== undefined);
assert.ok(voice);
const setup = { canonical, voice: { name: voice.name, xml: voice.xml } };

// Compare exact syntax locations. The XML libraries supply different error text.
function comparable(report, label) {
  return {
    ok: report.ok,
    diagnostics: report.diagnostics.map((issue) => {
      if (issue.code !== 'syntax') return issue;
      const { message, ...details } = issue;
      assert.ok(message, label);
      return details;
    }),
  };
}

function verifyStructure(actual, expected, label) {
  for (const [name, reference] of Object.entries(expected)) {
    const step = label + ' structure ' + name;
    const { layers, timeline, xml, csd } = actual[name];
    const ids = layers.map(({ id }) => id);
    assert.ok(
      ids.every((id) => typeof id === 'string' && id.length),
      step,
    );
    assert.equal(new Set(ids).size, ids.length, step);
    assert.deepEqual(
      layers.map(({ id: _id, ...fields }) => fields),
      reference.layers,
      step,
    );
    assert.equal(xml, reference.xml, step);
    assert.deepEqual(csd, reference.csd, step);
    verifyTimeline(timeline, reference.timeline, step);
  }
}

function verifyLayerChanges(actual, expected, label) {
  // A new instrument mints its own parameter identities on each host. Number
  // them in order of appearance so that wrong or repeated ones still differ.
  const mints = label.includes('track instruments are created');
  function comparable(contents) {
    if (!mints) return contents;
    const seen = new Map();
    return JSON.parse(
      JSON.stringify(contents).replace(
        /param-[0-9a-f-]{36}|library-instrument-track-[\w-]+/g,
        (id) => seen.get(id) ?? seen.set(id, `minted-${seen.size}`).get(id),
      ),
    );
  }
  function verify(snapshot, reference, stage) {
    const step = label + ' layer edit ' + stage;
    const { layers, timeline, ...contents } = snapshot;
    const { layers: expectedLayers, timeline: expectedTimeline, ...expectedContents } = reference;
    const ids = layers.map(({ id }) => id);
    assert.ok(
      ids.every((id) => typeof id === 'string' && id.length > 0),
      step,
    );
    assert.equal(new Set(ids).size, ids.length, step);
    assert.deepEqual(
      layers.map(({ id: _id, ...fields }) => fields),
      expectedLayers,
      step,
    );
    assert.deepEqual(comparable(contents), comparable(expectedContents), step);
    verifyTimeline(timeline, expectedTimeline, step);
  }
  verify(actual.before, expected.before, 'before');
  assert.equal(actual.steps.length, expected.steps.length, label);
  for (const [index, snapshot] of actual.steps.entries()) {
    verify(snapshot, expected.steps[index], index);
  }
  verify(actual.reopened, expected.reopened, 'reopened');
}

function verifyObjectProperties(actual, expected, label) {
  function verify(snapshot, reference, stage) {
    const step = label + ' score object properties ' + stage;
    const { timeline, ...contents } = snapshot;
    const { timeline: expectedTimeline, ...expectedContents } = reference;
    assert.deepEqual(contents, expectedContents, step);
    verifyTimeline(timeline, expectedTimeline, step);
  }
  verify(actual.before, expected.before, 'before');
  assert.equal(actual.steps.length, expected.steps.length, label);
  for (const [index, snapshot] of actual.steps.entries()) {
    verify(snapshot, expected.steps[index], index);
  }
  verify(actual.reopened, expected.reopened, 'reopened');
}

function midiInputReference(project, edits) {
  const midi = project.getMidiInputProcessor();
  const state = () => {
    const { scaleName, baseFrequency, octave, ratios } = midi.getScale();
    const snapshot = {
      keyMapping: midi.getKeyMapping(),
      velocityMapping: midi.getVelocityMapping(),
      pitchConstant: midi.getPitchConstant(),
      ampConstant: midi.getAmpConstant(),
      scale: { name: scaleName, baseFrequency, octave, ratios },
    };
    const values = [
      [0, 0],
      [59, 1],
      [60, 64],
      [61, 90],
      [70, 126],
      [127, 127],
      [255, 255],
    ].map(([midiNote, velocity]) => {
      const mapped = mapMidiTrigger(midi, { midiNote, velocity, channel: 0 });
      return [Number(mapped.mappedPitchValue), Number(mapped.mappedAmplitudeValue)];
    });
    return { snapshot, values };
  };
  const before = state();
  const steps = edits.map(({ keyMapping, velocityMapping, pitchConstant, ampConstant, scale }) => {
    if (keyMapping !== undefined) midi.setKeyMapping(keyMapping);
    if (velocityMapping !== undefined) midi.setVelocityMapping(velocityMapping);
    if (pitchConstant !== undefined) midi.setPitchConstant(pitchConstant);
    if (ampConstant !== undefined) midi.setAmpConstant(ampConstant);
    if (scale) {
      const { name, ...intervals } = scale;
      midi.setScale(Object.assign(new Scale(), intervals, { scaleName: name }));
    }
    return state();
  });
  return { before, steps, xml: project.saveToString() };
}

function verifyProjects(host, results, cases, expected) {
  assert.equal(results.length, cases.length, host);
  const allIds = ['sparse', 'fresh sparse'].flatMap((name) => {
    const index = cases.findIndex((test) => test.name === name);
    return results[index].view.parameterIds;
  });
  assert.equal(new Set(allIds).size, 10, host + ' fresh identities');
  for (const [i, result] of results.entries()) {
    const label = host + ' / ' + cases[i].name;
    const reference = expected[i];
    if (reference?.arrangement && reference.verifyExchange) {
      const { verifyExchange, ...expectedResult } = reference;
      assert.deepEqual(result, expectedResult, label);
      const { reopened, diagnostics } = result.arrangement;
      const returned = load(reopened.xml, diagnostics);
      assert.equal(returned.saveToString(), reopened.xml, label + ' TS re-save');
      verifyExchange(returned, result.arrangement, label);
      continue;
    }
    if (reference?.scheduledScore || reference?.preparedTrack) {
      assert.deepEqual(result, reference, label);
      continue;
    }
    if (reference?.authoring) {
      assert.deepEqual(result.report, reference.report, label);
      verifyStructure(result.authoring, reference.authoring, label);
      continue;
    }
    if (reference?.patternGrid) {
      verifyPatternGrid(result, reference, label);
      continue;
    }
    if (reference?.pianoRoll) {
      verifyPianoRoll(result, reference, label);
      continue;
    }
    if (reference?.automationPlayback) {
      assert.deepEqual(result.report, reference.report, label);
      verifyAutomationPlayback(
        result.automationPlayback,
        reference.automationPlayback,
        host,
        label,
      );
      continue;
    }
    if (cases[i].launcherScript && host !== 'Native Rust') {
      assert.deepEqual(result.report, reference.report, label);
      assert.match(result.launcherRefused, /need a javascript runtime for scene/, label);
      continue;
    }
    if (
      reference?.arrangement ||
      reference?.automation ||
      reference?.projectSource ||
      reference?.midiInput ||
      reference?.scratchPad ||
      reference?.live ||
      reference?.launcher ||
      reference?.clips ||
      reference?.scoreTiming ||
      reference?.projectOpcodes
    ) {
      assert.deepEqual(result, reference, label);
      continue;
    }
    if (reference?.meters) {
      assert.deepEqual(result, reference, label);
      continue;
    }
    if (reference?.mixer) {
      verifyMixer(result, reference, label);
      continue;
    }
    if (!reference) {
      assert.equal(result.report.ok, false, label);
      const error = result.report.diagnostics.at(-1);
      assert.equal(error.severity, 'error', label);
      assert.deepEqual(error.source, { kind: 'project', label: cases[i].name }, label);
      assert.ok(error.path && error.code && error.message && error.recovery, label);
      continue;
    }
    assert.deepEqual(comparable(result.report, label), comparable(reference.report, label), label);
    if (!result.report.ok) continue;
    assert.deepEqual(result.reopen, reference.reopen, label + ' canonical diagnostics');
    if (reference.instruments) {
      for (const key of ['instruments', 'updated']) {
        const ids = result[key].map(({ id }) => id);
        assert.ok(
          ids.every((id) => typeof id === 'string' && id.length),
          label,
        );
        assert.equal(new Set(ids).size, ids.length, label);
        assert.deepEqual(
          result[key].map(({ id: _id, ...fields }) => fields),
          reference[key],
          label,
        );
      }
    }
    if (reference.timeline) verifyTimeline(result.timeline, reference.timeline, label);
    assert.deepEqual(result.tables, reference.tables, label + ' table reservations');
    assert.deepEqual(result.csd, reference.csd, label + ' initial, edited and reloaded CSD');
    assert.equal(result.before, reference.before, label + ' initial XML');
    assert.equal(result.edited, reference.edited, label + ' edited XML');
    assert.deepEqual(result.view, reference.view, label + ' after Rust reload');
    assert.deepEqual(result.markers, reference.markers, label + ' marker edits and reopen');
    if (reference.placements) {
      const actual = result.placements;
      const expected = reference.placements;
      assert.equal(actual.steps.length, expected.steps.length, label + ' placement edits');
      function verifyPlacement(actual, expected, step) {
        const { timeline, ...fields } = actual;
        const { timeline: expectedTimeline, ...expectedFields } = expected;
        const stepLabel = label + ' placement ' + step;
        assert.deepEqual(fields, expectedFields, stepLabel);
        verifyTimeline(timeline, expectedTimeline, stepLabel);
      }
      for (const [i, step] of actual.steps.entries()) {
        verifyPlacement(step, expected.steps[i], i);
      }
      verifyPlacement(actual.reopened, expected.reopened, 'reopen');
    }
    if (reference.structure) verifyStructure(result.structure, reference.structure, label);
    if (reference.layers) verifyLayerChanges(result.layers, reference.layers, label);
    if (reference.objectProperties)
      verifyObjectProperties(result.objectProperties, reference.objectProperties, label);
    if (reference.selection) {
      for (const [stage, expected] of Object.entries(reference.selection)) {
        const { timeline, ...fields } = result.selection[stage];
        const { timeline: expectedTimeline, ...expectedFields } = expected;
        const step = label + ' selection ' + stage;
        assert.deepEqual(fields, expectedFields, step);
        verifyTimeline(timeline, expectedTimeline, step);
      }
    }
    const fromRust = load(result.edited, reference.reopen);
    assert.deepEqual(inspect(fromRust), reference.view, label + ' after TS reload');
    assert.equal(fromRust.saveToString(), result.edited, label + ' TS re-save');
    reference.verifyExchange?.(fromRust, result, label);
  }
  const compiled = cases.filter(
    (test) =>
      test.compile ||
      test.patternGridSteps ||
      test.clipRollMove ||
      test.pianoRollSteps ||
      test.arrangementSteps ||
      test.projectCode ||
      test.launcher ||
      test.clipsSteps ||
      test.scoreTimingSteps ||
      test.projectOpcodeSteps ||
      test.automation ||
      test.automationPlayback ||
      test.mixerSteps ||
      test.meters,
  ).length;
  console.log(
    host +
      ' passed ' +
      results.length +
      ' XML cases and ' +
      compiled +
      ' CSD cases, ' +
      cases.filter((c) => c.playback).length +
      ' playback and Blue Live pairs, ' +
      cases.filter((c) => c.runtime).length +
      ' runtime pairs, ' +
      cases.filter((c) => c.meters).length +
      ' optional meter cases',
  );
}
