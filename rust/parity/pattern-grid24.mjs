import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { Pattern, PatternObject, readProjectXml } = referenceRequire('index.js');
const fixture = '../../examples/soundObjects/patternObject.blue';

export function patternGridCases({ add }) {
  const xml = readFileSync(new URL(fixture, import.meta.url), 'utf8');
  // The original fixture has been reviewed for portable score generation.
  assert.equal(
    createHash('sha256').update(xml).digest('hex'),
    'ad15a2554cf2020d94f33b435c7860e982c29ee33991d75d77dd05c7cfa83fbc',
    'Review the updated PatternObject example before generation',
  );
  const cell = { row: 0, step: 1 };
  const paint = { type: 'setSteps', cells: [cell, { row: 0, step: 4 }, cell], enabled: true };
  add('placed PatternObject grid edits', xml, {
    patternGridSteps: [
      { op: { ...paint, cells: [] } },
      { op: { ...paint, cells: [cell, { row: 0, step: 16 }] }, invalid: 'step' },
      { op: { ...paint, cells: [cell, { row: 3, step: 1 }] }, invalid: 'row' },
      { op: paint, changes: 'csd' },
      { op: paint },
      { op: { type: 'setRowMute', row: 0, muted: true }, changes: 'csd' },
    ],
  });
  const rename = { type: 'setRowName', row: 0, name: '  Snare & <rim> 🎵  ' };
  const rewrite = {
    type: 'setRowScore',
    row: 0,
    score: '  i1 0 .25 91\n\ti2 .125 .125 73 ; accent & <echo>\n',
  };
  add('placed PatternObject row text edits', xml, {
    patternGridSteps: [
      { op: { ...rename, row: 3 }, invalid: 'row' },
      { op: { ...rewrite, row: 3 }, invalid: 'row' },
      { op: { ...rename, name: 'snare\u0000' }, invalid: 'text' },
      { op: { ...rewrite, score: 'i1 0 .25 90\u0000' }, invalid: 'text' },
      { op: rename, changes: 'xml' },
      { op: rename },
      { op: rewrite, changes: 'csd' },
      { op: rewrite },
    ],
  });
  add('placed PatternObject row and dimension edits', xml, {
    patternGridSteps: [
      { op: { type: 'removeRow', row: 3 }, invalid: 'row' },
      { op: { type: 'moveRow', row: 3, to: 0 }, invalid: 'row' },
      { op: { type: 'moveRow', row: 0, to: 3 }, invalid: 'row' },
      { op: { type: 'setBeats', beats: 0 }, invalid: 'dimension' },
      { op: { type: 'setBeats', beats: 65 }, invalid: 'dimension' },
      { op: { type: 'setSubdivisions', subdivisions: 0 }, invalid: 'dimension' },
      { op: { type: 'setSubdivisions', subdivisions: 65 }, invalid: 'dimension' },
      { op: { type: 'moveRow', row: 1, to: 1 } },
      { op: { type: 'setBeats', beats: 4 } },
      { op: { type: 'setSubdivisions', subdivisions: 4 } },
      { op: { type: 'setBeats', beats: 6 }, changes: 'xml' },
      { op: { type: 'setBeats', beats: 2 }, changes: 'csd' },
      { op: { type: 'addRow' }, changes: 'xml' },
      { op: { type: 'moveRow', row: 0, to: 3 }, changes: 'csd' },
      { op: { type: 'removeRow', row: 3 }, changes: 'csd' },
      { op: { type: 'setSubdivisions', subdivisions: 3 }, changes: 'csd' },
      { op: { type: 'removeRow', row: 0 }, changes: 'xml' },
      { op: { type: 'removeRow', row: 0 }, changes: 'xml' },
      { op: { type: 'removeRow', row: 0 }, changes: 'xml' },
      { op: { type: 'removeRow', row: 0 }, invalid: 'row' },
    ],
  });
  add('placed PatternObject identical row move', xml, {
    patternGridSteps: [
      { op: { type: 'addRow' }, changes: 'xml' },
      { op: { type: 'addRow' }, changes: 'xml' },
      { op: { type: 'moveRow', row: 3, to: 4 }, changes: 'position' },
      { op: { type: 'moveRow', row: 4, to: 4 } },
    ],
  });
}

function pattern(project) {
  const objects = [];
  for (const group of project.getScore()) {
    for (const layer of group) {
      for (const item of layer) {
        if (item instanceof PatternObject) objects.push(item);
      }
    }
  }
  assert.deepEqual(
    objects.map((object) => object.getName()),
    ['Pattern C'],
  );
  return objects[0];
}

export function patternGridReference(name, xml, edits) {
  const report = readProjectXml(xml, { kind: 'project', label: name });
  assert.ok(report.ok, JSON.stringify(report.diagnostics));
  const project = report.value;
  function capture(current) {
    const object = pattern(current);
    const rows = Array.from({ length: object.size() }, (_, index) => {
      const { patternName, patternScore, muted, solo, values } = object.getPattern(index);
      return {
        name: patternName,
        score: patternScore,
        muted,
        solo,
        steps: values.map((value) => (value ? '1' : '0')).join(''),
      };
    });
    return {
      grid: { beats: object.getBeats(), subdivisions: object.getSubDivisions(), rows },
      xml: current.saveToString(),
      csd: compilePair(current, () => current.saveToString()),
    };
  }

  const before = capture(project);
  assert.equal(before.grid.rows[0].steps[1], '0');
  const object = pattern(project);
  let previous = before;
  const steps = edits.map(({ op, invalid, changes }) => {
    if (!invalid) {
      switch (op.type) {
        case 'setSteps':
          for (const { row, step } of op.cells) object.getPattern(row).values[step] = op.enabled;
          break;
        case 'setRowMute':
          object.getPattern(op.row).muted = op.muted;
          break;
        case 'setRowName':
          object.getPattern(op.row).patternName = op.name;
          break;
        case 'setRowScore':
          object.getPattern(op.row).patternScore = op.score;
          break;
        case 'addRow':
          object.addPattern(new Pattern(object.getBeats() * object.getSubDivisions()));
          break;
        case 'removeRow':
          // Electron also rewrites the model's ordered _patterns list for removal and reorder.
          object._patterns.splice(op.row, 1);
          break;
        case 'moveRow': {
          const [row] = object._patterns.splice(op.row, 1);
          object._patterns.splice(op.to, 0, row);
          break;
        }
        case 'setBeats':
          object.setBeats(op.beats);
          break;
        case 'setSubdivisions':
          object.setSubDivisions(op.subdivisions);
          break;
        default:
          assert.fail('Unknown PatternObject edit ' + op.type);
      }
    }
    const snapshot = capture(project);
    const xmlChanged = snapshot.xml !== previous.xml;
    const changed = xmlChanged || (!invalid && op.type === 'moveRow' && op.row !== op.to);
    assert.equal(changed, Boolean(changes));
    assert.equal(xmlChanged, changes === 'xml' || changes === 'csd');
    for (const profile of ['toCSD', 'toDiskCSD']) {
      assert.equal(snapshot.csd[profile] !== previous.csd[profile], changes === 'csd');
      if (op.type === 'setRowScore' && changes === 'csd') {
        assert.match(previous.csd[profile], /^i1\t29\.0\t0\.25\t90$/m);
        assert.doesNotMatch(previous.csd[profile], /^i2\t29\.125\t0\.125\t73$/m);
        assert.match(snapshot.csd[profile], /^i1\t29\.0\t0\.25\t91$/m);
        assert.doesNotMatch(snapshot.csd[profile], /^i1\t29\.0\t0\.25\t90$/m);
        assert.match(snapshot.csd[profile], /^i2\t29\.125\t0\.125\t73$/m);
      }
      if (op.type === 'setSubdivisions' && changes === 'csd') {
        const notes = (csd) => csd.match(/^i[123]\t.*$/gm);
        const previousNotes = notes(previous.csd[profile]);
        const beforePattern = previousNotes.filter((line) => Number(line.split('\t')[1]) < 28);
        assert.equal(beforePattern.length, 90);
        assert.ok(previousNotes.length > beforePattern.length);
        assert.deepEqual(notes(snapshot.csd[profile]), beforePattern);
      }
    }
    if (!xmlChanged) assert.deepEqual(snapshot, previous);
    previous = snapshot;
    return { changed, ...snapshot };
  });
  const reloaded = readProjectXml(previous.xml, { kind: 'project', label: 'saved.blue' });
  assert.ok(reloaded.ok, JSON.stringify(reloaded.diagnostics));
  const reopened = capture(reloaded.value);
  assert.deepEqual(reopened, previous);
  return {
    report: { ok: report.ok, diagnostics: report.diagnostics },
    patternGrid: { before, steps, reopened, diagnostics: reloaded.diagnostics },
  };
}

export function verifyPatternGrid(actual, expected, label) {
  const byCode = (issues) => issues.toSorted((left, right) => left.code.localeCompare(right.code));
  assert.equal(actual.report.ok, true, label);
  assert.deepEqual(byCode(actual.report.diagnostics), byCode(expected.report.diagnostics), label);
  const { before, steps, reopened, diagnostics } = actual.patternGrid;
  const expectedGrid = expected.patternGrid;
  assert.deepEqual(diagnostics, expectedGrid.diagnostics, label + ' canonical diagnostics');

  // The legacy example has authored volume IDs but no panning parameter IDs.
  // Match the newly allocated IDs in each parameter's canonical XML position,
  // and reuse that fixed mapping for every edit and reload.
  const parameters = /(<parameter uniqueId=")([^"]+)(" name="([^"]+)")/g;
  const actualParameters = Array.from(before.xml.matchAll(parameters));
  const expectedParameters = Array.from(expectedGrid.before.xml.matchAll(parameters));
  assert.equal(actualParameters.length, expectedParameters.length, label);
  assert.equal(
    new Set(actualParameters.map((match) => match[2])).size,
    actualParameters.length,
    label,
  );
  const ids = new Map();
  for (const [index, [, , id, , name]] of actualParameters.entries()) {
    const [, , reference, , referenceName] = expectedParameters[index];
    assert.equal(name, referenceName, label);
    if (name === 'Volume') assert.equal(id, reference, label + ' authored volume ID');
    else ids.set(id, reference);
  }
  function compare(snapshot, reference, stage) {
    const xml = snapshot.xml.replace(
      parameters,
      (_, head, id, tail) => head + (ids.get(id) ?? id) + tail,
    );
    assert.deepEqual({ ...snapshot, xml }, reference, label + ' ' + stage);
  }

  compare(before, expectedGrid.before, 'original');
  assert.equal(steps.length, expectedGrid.steps.length, label);
  for (const [index, snapshot] of steps.entries()) {
    compare(snapshot, expectedGrid.steps[index], 'edit ' + index);
  }
  compare(reopened, expectedGrid.reopened, 'canonical reload');
}
