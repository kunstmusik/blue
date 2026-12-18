import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import test from 'node:test';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { checkDelivery, deliveryIssues } from './check-openspec-delivery.mjs';

const license = '## Constitution and license review\n\nOriginal code, no new dependencies.';
const design = '## UI scope\n\nNo visible change. Portable parser tests.\n\n' + license;
const source = 'packages/blue-app/src/main/application-menu.ts';
const ui = `## Electron UI reference\n\nCapture \`${source}\` at 8a9571755.\n\n` + license;
const tasks = [
  '## Delivery',
  '- [x] 2.1 Checks — Run `pnpm rust:verify`.',
  '- [x] 2.2 Licensing — Confirm provenance.',
  '- [x] 2.3 Review — Verify error handling.',
  '- [x] 2.4 Evidence — Record in `openspec/specs/project-xml/evidence.md`.',
].join('\n');
const inspect = (overrides) =>
  deliveryIssues({ design, tasks, archived: true, hasEvidence: () => true, ...overrides }).join(
    '\n',
  );

test('portable work needs a command, licensing, review and evidence', () => {
  assert.equal(inspect({}), '');
  for (const field of ['Checks', 'Licensing', 'Review', 'Evidence'])
    assert.match(inspect({ tasks: tasks.replace(field, 'Other') }), new RegExp(field));
  assert.match(inspect({ tasks: tasks.replace('pnpm rust:verify', 'run the suite') }), /runnable/);
  assert.match(inspect({ design: design.replace(license, '') }), /Constitution/);
  assert.match(inspect({ hasEvidence: () => false }), /Evidence/);
});

test('code examples and comments cannot provide required delivery fields', () => {
  for (const example of ['```md\n' + tasks + '\n```', '<!--\n' + tasks + '\n-->'])
    assert.match(inspect({ tasks: example }), /Checks/);
  assert.match(inspect({ design: '~~~\n' + design + '\n~~~' }), /Constitution/);
});

test('UI changes need an Electron source, revision, capture and comparison', () => {
  const comparison = 'Compare matched screenshots of Electron and GPUI.';
  const visual = tasks + '\n- [x] 2.5 Visual — ' + comparison;
  assert.equal(inspect({ design: ui, tasks: visual }), '');
  for (const valid of ['Compare matched screenshots.', 'Compare Electron and GPUI captures.'])
    assert.equal(inspect({ design: ui, tasks: visual.replace(comparison, valid) }), '');
  const grouped = 'packages/blue-app/src/{shared/app-zoom.ts,main/application-menu.ts}';
  assert.equal(inspect({ design: ui.replace(source, grouped), tasks: visual }), '');
  assert.match(inspect({ design: ui }), /Visual/);
  assert.match(inspect({ design: license }), /UI reference/);
  for (const value of ['packages/blue-app/', '8a9571755', 'Capture'])
    assert.match(inspect({ design: ui.replace(value, ''), tasks: visual }), /reference/);
  for (const directory of ['packages/blue-app/src/main/', 'packages/blue-app/src/v2.0/'])
    assert.match(inspect({ design: ui.replace(source, directory), tasks: visual }), /reference/);
  for (const invalid of [
    'Capture a screenshot.',
    'Compare a single screenshot.',
    'Compare GPUI screenshots.',
    'Take matched screenshots.',
  ])
    assert.match(
      inspect({ design: ui, tasks: visual.replace(comparison, invalid) }),
      /matched screenshot comparison/,
    );
});

test('drafts may start without tasks, closing and archived changes require completed work', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'blue-delivery-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const folder = join(root, 'openspec/changes');
  for (const name of ['archive', 'example', 'archive/2026-12-18-stabilize-project-targets'])
    mkdirSync(join(folder, name), { recursive: true });
  assert.deepEqual(checkDelivery(root), []);
  assert.match(checkDelivery(root, 'missing').join(), /No active/);
  assert.match(checkDelivery(root, 'example').join(), /Checks/);
  assert.match(checkDelivery(root, 'example').join(), /did not report valid task progress/);
  const pending = tasks.replaceAll('[x]', '[ ]');
  writeFileSync(join(folder, 'example/design.md'), design);
  writeFileSync(join(folder, 'example/tasks.md'), pending);
  assert.deepEqual(checkDelivery(root), []);
  assert.match(checkDelivery(root, 'example').join(), /open tasks/);
  const archived = join(folder, 'archive/2026-12-18-another');
  mkdirSync(archived);
  writeFileSync(join(archived, 'design.md'), design);
  writeFileSync(join(archived, 'tasks.md'), pending);
  assert.match(checkDelivery(root).join(), /another: Resolve open/);
});

test('closing uses pinned OpenSpec task counts, including hidden task lines', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'blue-delivery-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const changes = join(root, 'openspec/changes');
  const change = join(changes, 'example');
  const evidence = join(root, 'openspec/specs/project-xml');
  for (const directory of [change, evidence, join(changes, 'archive')])
    mkdirSync(directory, { recursive: true });
  writeFileSync(join(change, 'design.md'), design);
  writeFileSync(join(evidence, 'evidence.md'), 'Verified.');
  const taskFile = join(change, 'tasks.md');
  writeFileSync(taskFile, tasks + '\n- [ x ] Completed\n');
  assert.deepEqual(checkDelivery(root, 'example'), []);
  for (const pending of [
    '1. [ ] Pending',
    '- [~] Pending',
    '- [] Pending',
    '- [   ] Pending',
    '```md\n- [ ] Example\n```',
    '<!--\n- [ ] Comment\n-->',
  ]) {
    writeFileSync(taskFile, tasks + '\n\n## Other work\n\n' + pending + '\n');
    assert.deepEqual(
      checkDelivery(root, 'example'),
      ['example: Resolve open tasks before archiving.'],
      pending,
    );
  }
});

test('the delivery CLI runs when invoked by an absolute symlink', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'blue-delivery-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const scripts = join(root, 'scripts');
  symlinkSync(fileURLToPath(new URL('.', import.meta.url)), scripts, 'junction');
  const result = spawnSync(
    process.execPath,
    [join(scripts, 'check-openspec-delivery.mjs'), '--invalid'],
    { encoding: 'utf8' },
  );
  assert.equal(result.status, 1, result.error?.message);
  assert.match(result.stderr, /Usage: node scripts\/check-openspec-delivery\.mjs/);
});
