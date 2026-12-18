// OpenSpec validates artifact structure. These are the additional Blue handoff
// fields. Never execute a command copied from a change.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

// Preserve the exact historical records at 8a9571755, including archives
// created on the day the new rules took effect. New changes must pass.
const historical = new Set([
  '2026-12-17-promote-rust-workbench',
  '2026-12-17-set-desktop-icon-and-fonts',
  '2026-12-18-add-project-transport',
  '2026-12-18-add-workbench-files',
  '2026-12-18-add-workbench-welcome',
  '2026-12-18-address-score-objects',
  '2026-12-18-browse-score-timeline',
  '2026-12-18-create-duplicate-delete-score-objects',
  '2026-12-18-display-project-time-rulers',
  '2026-12-18-dock-score-object-editor',
  '2026-12-18-edit-generic-instruments',
  '2026-12-18-edit-score-markers-and-snap',
  '2026-12-18-extend-project-compatibility',
  '2026-12-18-integrate-java-runtime',
  '2026-12-18-match-electron-transport',
  '2026-12-18-move-and-resize-score-objects',
  '2026-12-18-pin-example-csd-generation',
  '2026-12-18-render-machine-automation',
  '2026-12-18-render-portable-scores',
  '2026-12-18-restore-project-time-migrations',
  '2026-12-18-separate-project-session',
  '2026-12-18-stabilize-project-targets',
  '2026-12-18-unify-project-operations',
]);

// A quoted checklist or a commented-out example is not a delivery record.
function prose(markdown) {
  let fence;
  return markdown
    .replace(/<!--[\s\S]*?(?:-->|$)/g, '')
    .split(/\r?\n/)
    .filter((line) => {
      const delimiter = line.match(/^ {0,3}(`{3,}|~{3,})(.*)$/);
      if (!fence && !delimiter) return true;
      if (!fence) fence = delimiter[1];
      else if (delimiter?.[1].startsWith(fence) && !delimiter[2].trim()) fence = undefined;
      return false;
    })
    .join('\n');
}

function section(markdown, heading) {
  const lines = markdown.split(/\r?\n/);
  const start = lines.findIndex((line) => line.trim() === '## ' + heading);
  if (start < 0) return '';
  const body = lines.slice(start + 1);
  const end = body.findIndex((line) => /^#{1,2}\s/.test(line));
  return body
    .slice(0, end < 0 ? body.length : end)
    .join('\n')
    .trim();
}

const sourceDirectories = String.raw`(?:[\w-][\w.-]*/)*`;
const sourcePath = String.raw`${sourceDirectories}[\w-][\w.-]*\.[a-z\d]+`;
const electronSource = new RegExp(
  String.raw`\bpackages/blue-app/(?:${sourcePath}|${sourceDirectories}\{${sourcePath}(?:,${sourcePath})+\})(?![\w/-]|\.[\w/])`,
  'i',
);

export function deliveryIssues({ design, tasks, archived, hasEvidence }) {
  const issues = [];
  design = prose(design);
  tasks = prose(tasks);
  const ui = section(design, 'Electron UI reference');
  const scope = section(design, 'UI scope');
  if (ui) {
    if (
      scope ||
      !electronSource.test(ui) ||
      !/\b[a-f\d]{7,40}\b/i.test(ui) ||
      !/capture|screenshot/i.test(ui)
    )
      issues.push(
        'Use one Electron UI reference with a source path, revision and capture baseline.',
      );
  } else if (!/^No visible change\.\s+\S/.test(scope)) {
    issues.push('Include an Electron UI reference or explain the nonvisual change under UI scope.');
  }
  if (!section(design, 'Constitution and license review'))
    issues.push('Include the Constitution and license review in design.md.');

  const delivery = section(tasks, 'Delivery');
  const entries = [
    ...delivery.matchAll(
      /^- \[([ xX])\] (?:\d+(?:\.\d+)* )?(Checks|Licensing|Review|Evidence|Visual) — (.+)$/gm,
    ),
  ];
  const required = ['Checks', 'Licensing', 'Review', 'Evidence'];
  if (ui) required.push('Visual');
  for (const field of required) {
    const matches = entries.filter((m) => m[2] === field);
    if (matches.length !== 1 || !matches[0][3].trim()) {
      issues.push('Expected one ' + field + ' task under ## Delivery.');
      continue;
    }
    const [, state, , value] = matches[0];
    if (
      field === 'Checks' &&
      !/`(?:pnpm|cargo|node|git|sh|python3|cmake|ctest) [^`\n]+`/.test(value)
    )
      issues.push('Checks needs a runnable command in backticks.');
    if (field === 'Visual') {
      const matched =
        /\b(?:matched|paired|side[- ]by[- ]side)\b/i.test(value) ||
        (/\bElectron\b/i.test(value) && /\bGPUI\b/i.test(value));
      if (
        !matched ||
        !/\bcompar(?:e[sd]?|ing|isons?)\b/i.test(value) ||
        !/\b(?:screenshots|captures)\b/i.test(value)
      )
        issues.push('Visual needs a matched screenshot comparison.');
    }
    if (field === 'Evidence') {
      const path = value.match(
        /`(openspec\/specs\/[a-z0-9-]+(?:\/[a-z0-9-]+)*\/evidence\.md)`/i,
      )?.[1];
      if (!path || ((archived || state !== ' ') && !hasEvidence(path)))
        issues.push(
          'Evidence needs a durable capability evidence.md path in backticks. It must exist on completion.',
        );
    }
  }
  return issues;
}

function listTaskProgress(root) {
  const moduleUrl = import.meta.resolve('@fission-ai/openspec');
  const cli = fileURLToPath(new URL('../bin/openspec.js', moduleUrl));
  const output = execFileSync(process.execPath, [cli, 'list', '--all', '--json'], {
    cwd: root,
    encoding: 'utf8',
    env: { ...process.env, OPENSPEC_TELEMETRY: '0' },
  });
  // OpenSpec counts tasks from the raw artifact using the change's schema.
  // That includes checkboxes hidden from the delivery field checks above.
  return new Map(
    JSON.parse(output).changes.map((entry) => [
      entry.archived ? 'archive/' + entry.name : entry.name,
      entry,
    ]),
  );
}

export function checkDelivery(root, closing) {
  const changes = join(root, 'openspec/changes');
  const errors = [];
  let found = !closing;
  let taskProgress;
  for (const archived of [false, true]) {
    const parent = archived ? join(changes, 'archive') : changes;
    for (const entry of readdirSync(parent, { withFileTypes: true })) {
      const name = entry.name;
      if (!entry.isDirectory() || name === 'archive' || (archived && historical.has(name)))
        continue;
      const dir = join(parent, name);
      const read = (path) => (existsSync(path) ? readFileSync(path, 'utf8') : '');
      const tasks = read(join(dir, 'tasks.md'));
      const ready = !archived && closing === name;
      if (ready) found = true;
      // OpenSpec allows a proposal to be drafted before implementation tasks.
      if (!archived && !ready && !existsSync(join(dir, 'tasks.md'))) continue;
      const issues = deliveryIssues({
        tasks,
        design: read(join(dir, 'design.md')),
        archived: archived || ready,
        hasEvidence: (path) => Boolean(read(join(root, path)).trim()),
      });
      if (archived || ready) {
        taskProgress ??= listTaskProgress(root);
        const { totalTasks, completedTasks } =
          taskProgress.get(archived ? 'archive/' + name : name) ?? {};
        if (
          !Number.isSafeInteger(totalTasks) ||
          totalTasks <= 0 ||
          !Number.isSafeInteger(completedTasks) ||
          completedTasks < 0 ||
          completedTasks > totalTasks
        )
          issues.push('OpenSpec did not report valid task progress.');
        else if (completedTasks < totalTasks) issues.push('Resolve open tasks before archiving.');
      }
      for (const issue of issues) errors.push(name + ': ' + issue);
    }
  }
  if (!found) errors.push('No active change named ' + closing);
  return errors;
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  if (args.length && (args.length !== 2 || args[0] !== '--closing' || !args[1]))
    throw new Error('Usage: node scripts/check-openspec-delivery.mjs [--closing change-name]');
  const issues = checkDelivery(fileURLToPath(new URL('../', import.meta.url)), args[1]);
  if (issues.length) {
    console.error(issues.join('\n') + '\nSee openspec/delivery.md for the checklist.');
    process.exitCode = 1;
  } else console.log('OpenSpec delivery records passed.');
}
