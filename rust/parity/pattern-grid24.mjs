import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { PatternObject, readProjectXml } = referenceRequire('index.js');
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
      { op: paint },
      { op: paint },
      { op: { type: 'setRowMute', row: 0, muted: true } },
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
  const steps = edits.map(({ op, invalid }) => {
    if (!invalid) {
      if (op.type === 'setSteps') {
        for (const { row, step } of op.cells) object.getPattern(row).values[step] = op.enabled;
      } else {
        object.getPattern(op.row).muted = op.muted;
      }
    }
    const snapshot = capture(project);
    const changed = snapshot.xml !== previous.xml;
    if (changed) {
      assert.notEqual(snapshot.csd.toCSD, previous.csd.toCSD);
      assert.notEqual(snapshot.csd.toDiskCSD, previous.csd.toDiskCSD);
    } else {
      assert.deepEqual(snapshot, previous);
    }
    previous = snapshot;
    return { changed, ...snapshot };
  });
  assert.deepEqual(
    steps.map(({ changed }) => changed),
    [false, false, false, true, false, true],
  );
  assert.equal(previous.grid.rows[0].steps[1], '1');
  assert.equal(previous.grid.rows[0].muted, true);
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
