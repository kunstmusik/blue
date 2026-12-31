// Ordinary CSD, without host execution. Electron still names the Mixer even
// when Csound would give it a lower number than its only source.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';

function expected(csd, target) {
  const header = '\tinstr BlueMixer\t;Blue Mixer Instrument';
  const event = 'i"BlueMixer"\t0.0\t6';
  const lines = csd.split('\n');
  for (const line of [header, event, 'i' + target + '\t0.0\t6']) {
    assert.equal(lines.filter((value) => value === line).length, 1, line);
  }
  assert.equal(csd.match(/BlueMixer/g)?.length, 2);
  if (target === 1) return csd;
  lines[lines.indexOf(header)] = '\tinstr 3\t;Blue Mixer Instrument';
  lines[lines.indexOf(event)] = 'i3\t0.0\t6';
  return lines.join('\n');
}

// Also evaluated inside Chromium, where Node imports are unavailable.
async function generate(xml, Binding) {
  const Model = Binding ?? (await import('/blue_data_wasm.js')).Project;
  const project = new Model();
  try {
    const read = (input) => {
      const report = JSON.parse(project.loadXml(input, 'Mixer order', 'order'));
      if (!report.ok) throw new Error(JSON.stringify(report.diagnostics));
      return { saved: project.saveXml(), realtime: project.toCSD(), disk: project.toDiskCSD() };
    };
    const original = read(xml);
    return [original, read(original.saved)];
  } finally {
    project.free();
  }
}

export async function checkMixerOrder({ page, Project, readProjectXml }) {
  const dense = readFileSync(
    new URL('../fixtures/live-terminal-return.blue', import.meta.url),
    'utf8',
  );
  assert.equal(
    createHash('sha256').update(dense).digest('hex'),
    '6d5c033ad1db46980b90ead4d193de10788beda87d074a94da52b2def0df9aea',
    'Review the Mixer fixture before generating TypeScript CSD',
  );
  const sparse = dense
    .replace('arrangementId="1"', 'arrangementId="2"')
    .replace('<name>1</name>', '<name>2</name>')
    .replace('<score>i1 0 6', '<score>i2 0 6');
  for (const [target, xml] of [
    [1, dense],
    [2, sparse],
  ]) {
    const report = readProjectXml(xml);
    assert.ok(report.ok, JSON.stringify(report.diagnostics));
    const result = await generate(xml, Project);
    const [original, reopened] = result;
    assert.deepEqual(reopened, original, 'Mixer order changed on canonical reload');
    assert.equal(original.realtime, expected(report.value.toCSD(), target));
    assert.equal(original.disk, expected(report.value.toDiskCSD(), target));
    if (page) assert.deepEqual(await page.evaluate(generate, xml), result);
  }
}
