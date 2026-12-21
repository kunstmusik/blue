import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { inspectInventory, summarizeInventory } from './check-electron-parity.mjs';

const matrix = [
  '## Window panels',
  '### Editors',
  '| Electron panel | Load/save | Create | Edit | Play/render | UI/keys | Evidence and next check |',
  '| --- | --- | --- | --- | --- | --- | --- |',
  '| Score | Checked | Partial | Open | Partial | ? | [replay] |',
  '| Mixer | Checked | Checked | Checked | — | — | [replay] |',
].join('\n');

const workflow = [
  '## File flows',
  '| Electron entry | Status | Evidence and next check |',
  '| :--- | ---: | --- |',
  '| Load | Checked | [replay] |',
  '| Import | Partial | [replay] |',
].join('\n');

const checklist = [
  '## Cumulative desktop acceptance',
  '**Partial.** Two checks have run.',
  '| Step | What to demonstrate in the app | Current evidence and next check |',
  '| --- | --- | --- |',
  '| Save and reopen | Round trip the project | Open another fixture next |',
].join('\n');

test('reports sections, dimensions and row memberships without counting cells as workflows', () => {
  const report = summarizeInventory(
    [
      checklist,
      matrix,
      workflow,
      '```md',
      '| broken example |',
      '```',
      '<!-- | ignored | -->',
    ].join('\n\n'),
  );
  assert.deepEqual(report.rowTypes, { checklist: 1, workflow: 2, matrix: 2 });
  assert.deepEqual(report.unresolvedRowsByType, {
    workflow: { Partial: 1, Open: 0, '?': 0, anyUnresolved: 1 },
    matrix: { Partial: 1, Open: 1, '?': 1, anyUnresolved: 1 },
  });
  assert.deepEqual(report.sections[0], {
    section: ['Cumulative desktop acceptance'],
    type: 'checklist',
    rows: 1,
    declaredStatus: 'Partial',
  });
  const [, panels, files] = report.sections;
  assert.deepEqual(panels.section, ['Window panels', 'Editors']);
  assert.deepEqual(panels.rowsWith, { Partial: 1, Open: 1, '?': 1, anyUnresolved: 1 });
  assert.deepEqual(panels.dimensions['Load/save'], {
    Checked: 2,
    Partial: 0,
    Open: 0,
    '?': 0,
    '—': 0,
  });
  assert.equal(panels.dimensions['Play/render']['—'], 1);
  assert.equal(files.dimensions.Status.Checked, 1);
  assert.equal(files.rowsWith.anyUnresolved, 1);
});

test('rejects ambiguous or malformed table data with its source line', () => {
  for (const [source, error] of [
    [
      matrix.replace('Partial | Open', 'Almost | Open'),
      /electron-parity\.md:5: Unknown Create status/,
    ],
    [
      matrix.replace('Partial | Open', ' | Open'),
      /electron-parity\.md:5: Table cells must be explicit/,
    ],
    [matrix.replace(' | Partial | Open', ' | Open'), /electron-parity\.md:5: Row width/],
    [matrix.replace('Load/save', 'Persistence'), /electron-parity\.md:3: Unrecognized/],
    [matrix.replace('| --- |', '| - |'), /electron-parity\.md:4: Missing table separator/],
    ['## Document without a table', /No inventory tables/],
  ]) {
    assert.throws(() => summarizeInventory(source), error);
  }
});

test('rejects a missing leading pipe on the final workflow row', () => {
  const windows = workflow.replace(
    '| Import | Partial | [replay] |',
    '| Windows transport | Open | Still pending |',
  );
  assert.equal(summarizeInventory(windows).rowTypes.workflow, 2);
  for (const malformed of [
    'Windows transport | Open | Still pending |',
    'Windows transport | Open | Still pending',
  ]) {
    assert.throws(
      () =>
        summarizeInventory(
          windows.replace('| Windows transport | Open | Still pending |', malformed),
        ),
      /electron-parity\.md:5: Table rows must start with a pipe/,
    );
  }
});

test('requires the cumulative checklist to explicitly declare its status', () => {
  for (const invalid of ['Partial', '**Parital.**', '']) {
    assert.throws(
      () => summarizeInventory(checklist.replace('**Partial.** Two checks have run.', invalid)),
      /Cumulative desktop acceptance must declare a valid status/,
    );
  }
  const checked = checklist.replace('**Partial.**', '**Checked.**');
  assert.equal(summarizeInventory(checked).sections[0].declaredStatus, 'Checked');
});

test('requires a Markdown link in the evidence cell of a Checked row', () => {
  for (const evidence of ['Results recorded', 'Example `[replay]`']) {
    assert.throws(
      () =>
        summarizeInventory(
          matrix.replace(
            '| Score | Checked | Partial | Open | Partial | ? | [replay] |',
            `| Score | Checked | Partial | Open | Partial | ? | ${evidence} |`,
          ),
        ),
      /electron-parity\.md:5: A Checked row needs a link in its evidence cell/,
    );
  }
  const sourceOnly = workflow.replace(
    '| Load | Checked | [replay] |',
    '| [Load](source.ts) | Checked | Results recorded |',
  );
  assert.throws(
    () => summarizeInventory(sourceOnly),
    /A Checked row needs a link in its evidence cell/,
  );
  const inline = workflow.replace(
    '| Load | Checked | [replay] |',
    '| Load | Checked | [results](evidence.md#engine) |',
  );
  assert.equal(summarizeInventory(inline).rowTypes.workflow, 2);
});

function fixture(t, source) {
  const repo = mkdtempSync(join(tmpdir(), 'blue-parity-inventory-'));
  t.after(() => rmSync(repo, { recursive: true, force: true }));
  mkdirSync(join(repo, 'openspec'));
  writeFileSync(join(repo, 'openspec', 'electron-parity.md'), source);
  writeFileSync(
    join(repo, 'openspec', 'evidence.md'),
    '# Replay & Save\n## Engine\n## Engine\n```md\n## Hidden example\n```\n<a id="snapshot"></a>\n',
  );
  return repo;
}

test('checks local inline and named links, fragments and duplicate headings', (t) => {
  const source = [
    workflow,
    '[replay]: evidence.md#replay--save',
    '[Second anchor][ENGINE] and [current section](#file-flows).',
    '[Engine]: evidence.md#engine-1',
    '[Snapshot](evidence.md#snapshot) is distinct from [the anchor][engine].',
    '[External documentation](https://example.invalid/guide) and example `[literal brackets]` are ignored.',
    '[`Same target`](evidence.md#replay--save) is counted once.',
  ].join('\n\n');
  assert.equal(inspectInventory(fixture(t, source)).localLinkTargets, 4);
});

test('reports undefined references and broken evidence paths or anchors', (t) => {
  assert.throws(
    () => inspectInventory(fixture(t, workflow)),
    /:4: Undefined link reference "replay"/,
  );
  const source = [
    workflow,
    '[replay]: evidence.md#hidden-example',
    '[Missing](absent.md) [Encoded](%no.md) [Outside](../../outside.md)',
  ].join('\n\n');
  assert.throws(
    () => inspectInventory(fixture(t, source)),
    (error) => {
      assert.match(error.message, /Unknown Markdown anchor "evidence\.md#hidden-example"/);
      assert.match(error.message, /Missing link target "absent\.md"/);
      assert.match(error.message, /Invalid link encoding "%no\.md"/);
      assert.match(error.message, /Link escapes the repository "\.\.\/\.\.\/outside\.md"/);
      return true;
    },
  );
});

test('command emits repeatable JSON from a different working directory and fails on malformed inventory', (t) => {
  const repo = fixture(t, workflow + '\n\n[replay]: evidence.md#engine\n');
  mkdirSync(join(repo, 'scripts'));
  const script = join(repo, 'scripts', 'check-electron-parity.mjs');
  copyFileSync(new URL('./check-electron-parity.mjs', import.meta.url), script);
  const run = (...args) =>
    spawnSync(process.execPath, [script, ...args], { cwd: tmpdir(), encoding: 'utf8' });
  const result = run('--json');
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout, run('--json').stdout);
  assert.deepEqual(JSON.parse(result.stdout), inspectInventory(repo));
  assert.match(run().stdout, /Rows with any unresolved cell: 1/);
  writeFileSync(join(repo, 'openspec', 'electron-parity.md'), '## Inventory');
  const invalid = run();
  assert.equal(invalid.status, 1);
  assert.equal(invalid.stdout, '');
  assert.match(invalid.stderr, /No inventory tables found/);
});
