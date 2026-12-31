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
  '| Score | Verified | Partial | Missing | Partial | Unverified | [replay]. **Next** Replay the fixture. |',
  '| Mixer | Verified | Verified | Verified | Not applicable | Not applicable | [replay] |',
].join('\n');

const workflow = [
  '## File flows',
  '| Electron entry | Status | Evidence and next check |',
  '| :--- | ---: | --- |',
  '| Load | Verified | [replay] |',
  '| Import | Partial | [replay] |',
].join('\n');

const checklist = [
  '## Cumulative desktop acceptance',
  '**Partial.** Two checks have run.',
  '| Step | What to demonstrate in the app | Current evidence and next check |',
  '| --- | --- | --- |',
  '| Save and reopen | Round trip the project | Missing another fixture next |',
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
    workflow: { Partial: 1, Missing: 0, Unverified: 0, Deferred: 0, anyUnresolved: 1 },
    matrix: { Partial: 1, Missing: 1, Unverified: 1, Deferred: 0, anyUnresolved: 1 },
  });
  assert.deepEqual(report.sections[0], {
    section: ['Cumulative desktop acceptance'],
    type: 'checklist',
    rows: 1,
    declaredStatus: 'Partial',
  });
  const [, panels, files] = report.sections;
  assert.deepEqual(panels.section, ['Window panels', 'Editors']);
  assert.deepEqual(panels.rowsWith, {
    Partial: 1,
    Missing: 1,
    Unverified: 1,
    Deferred: 0,
    anyUnresolved: 1,
  });
  assert.deepEqual(panels.dimensions['Load/save'], {
    Verified: 2,
    'Intentionally different': 0,
    Partial: 0,
    Missing: 0,
    Unverified: 0,
    Deferred: 0,
    'Not applicable': 0,
  });
  assert.equal(panels.dimensions['Play/render']['Not applicable'], 1);
  assert.equal(files.dimensions.Status.Verified, 1);
  assert.equal(files.rowsWith.anyUnresolved, 1);
});

test('rejects ambiguous or malformed table data with its source line', () => {
  for (const [source, error] of [
    [
      matrix.replace('Partial | Missing', 'Almost | Missing'),
      /electron-parity\.md:5: Unknown Create status/,
    ],
    [
      matrix.replace('Partial | Missing', ' | Missing'),
      /electron-parity\.md:5: Table cells must be explicit/,
    ],
    [matrix.replace(' | Partial | Missing', ' | Missing'), /electron-parity\.md:5: Row width/],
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
    '| Windows transport | Missing | **Next** Test the Windows engine |',
  );
  assert.equal(summarizeInventory(windows).rowTypes.workflow, 2);
  for (const malformed of [
    'Windows transport | Missing | **Next** Test the Windows engine |',
    'Windows transport | Missing | **Next** Test the Windows engine',
  ]) {
    assert.throws(
      () =>
        summarizeInventory(
          windows.replace(
            '| Windows transport | Missing | **Next** Test the Windows engine |',
            malformed,
          ),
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
  const checked = checklist.replace('**Partial.**', '**Verified.** [replay]');
  assert.equal(summarizeInventory(checked).sections[0].declaredStatus, 'Verified');
});

test('requires a Markdown link in the evidence cell of a Verified row', () => {
  for (const evidence of [
    'Results recorded',
    'Example `[replay]`',
    '[placeholder](javascript:void)',
  ]) {
    assert.throws(
      () =>
        summarizeInventory(
          matrix.replace(
            '| Score | Verified | Partial | Missing | Partial | Unverified | [replay]. **Next** Replay the fixture. |',
            `| Score | Verified | Partial | Missing | Partial | Unverified | ${evidence} |`,
          ),
        ),
      /electron-parity\.md:5: A Verified disposition needs a local evidence link/,
    );
  }
  const sourceOnly = workflow.replace(
    '| Load | Verified | [replay] |',
    '| [Load](source.ts) | Verified | Results recorded |',
  );
  assert.throws(
    () => summarizeInventory(sourceOnly),
    /A Verified disposition needs a local evidence link/,
  );
  const inline = workflow.replace(
    '| Load | Verified | [replay] |',
    '| Load | Verified | [results](evidence.md#engine) |',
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

test('requires a reason and a named next check for deferred work', () => {
  const row = (evidence) =>
    workflow.replace('| Import | Partial | [replay] |', `| Import | Deferred | ${evidence} |`);
  assert.throws(
    () => summarizeInventory(row('**Next** Check recovery in Phase 180.')),
    /needs a Reason/,
  );
  assert.throws(
    () => summarizeInventory(row('**Reason** Waiting for native confirmation.')),
    /needs a Next check/,
  );
  assert.throws(
    () => summarizeInventory(row('**Reason** **Next** Check recovery.')),
    /needs a Reason/,
  );
  assert.throws(
    () => summarizeInventory(row('`**Reason** fake` **Next** Check recovery.')),
    /needs a Reason/,
  );
  assert.throws(
    () => summarizeInventory(row('**Reason** Requires review. `**Next** fake`')),
    /needs a Next check/,
  );
  const report = summarizeInventory(
    row('**Reason** Requires native qualification. **Next** Check recovery in Phase 180.'),
  );
  assert.equal(report.sections[0].dimensions.Status.Deferred, 1);
});

test('keeps intentional differences and missing observations distinct', () => {
  const row = (status, evidence) =>
    workflow.replace('| Import | Partial | [replay] |', `| Import | ${status} | ${evidence} |`);
  assert.throws(
    () => summarizeInventory(row('Intentionally different', 'Changed behavior.')),
    /needs a Reason/,
  );
  assert.throws(
    () => summarizeInventory(row('Unverified', 'Outcome unknown.')),
    /needs a Next check/,
  );
  const report = summarizeInventory(
    row('Intentionally different', '**Reason** GPUI exposes a native menu.'),
  );
  assert.equal(report.sections[0].dimensions.Status['Intentionally different'], 1);
  assert.equal(report.sections[0].rowsWith.anyUnresolved, 0);
});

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

test('requires a resolved local evidence target outside the inventory itself', (t) => {
  for (const target of ['#file-flows', 'electron-parity.md', 'https://example.invalid/evidence']) {
    const source = workflow + '\n\n[replay]: ' + target;
    assert.throws(() => inspectInventory(fixture(t, source)), /needs a local evidence link/);
  }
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
