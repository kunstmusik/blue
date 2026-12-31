import { readFileSync, realpathSync } from 'node:fs';
import { dirname, extname, isAbsolute, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const inventory = 'openspec/electron-parity.md';
const root = fileURLToPath(new URL('../', import.meta.url));
const dimensionNames = ['Load/save', 'Create', 'Edit', 'Play/render', 'UI/keys'];
const unresolved = ['Partial', 'Missing', 'Unverified', 'Deferred'];
const labels = ['Verified', 'Intentionally different', ...unresolved, 'Not applicable'];
const inlineCode = /(`+).*?\1/g;
const outsideLink = /^(?:[a-z][a-z0-9+.-]*:|\/\/)/i;
const summaryStatus = /^\*\*([^*]+?)\.?\*\*/;
const followup = /(?<!\\)\*\*Next\*\*\s+(?=[^*]*[\p{L}\p{N}])/u;
const reason = /(?<!\\)\*\*Reason\*\*\s+(?=[^*]*[\p{L}\p{N}])/u;
const definitions = /^\[([^\]]+)\]:\s*(?:<([^>]+)>|(\S+))/;
const links =
  /(?<ticks>`+).*?\k<ticks>|(?<!\\)\[(?<label>[^\][]+)\](?:\((?:<(?<angle>[^>]+)>|(?<path>[^\s)]+))(?:\s+["'][^"']*["'])?\)|\[(?<reference>[^\]]*)\])?/g;
const heading = /^(#{1,6})\s+(.+?)(?:\s+#+)?$/;
const tablePipe = /(?<!\\)\|/;

// Inventory and evidence use ATX headings, pipe tables and ordinary Markdown links.
function documentLines(source) {
  let fence;
  const prose = source.replace(/<!--[\s\S]*?(?:-->|$)/g, (text) => text.replace(/[^\n]/g, ' '));
  return prose.split(/\r?\n/).map((original, index) => {
    const text = original.trim();
    const mark = text.match(/^(`{3,}|~{3,})(.*)$/);
    if (mark && !fence) {
      fence = mark[1];
      return { text: '', number: index + 1 };
    }
    if (fence) {
      if (mark && mark[1].startsWith(fence) && !mark[2].trim()) fence = undefined;
      return { text: '', number: index + 1 };
    }
    return { text, number: index + 1 };
  });
}

function rowCells(text, number) {
  if (!text.startsWith('|')) fail(number, 'Table rows must start with a pipe.');
  if (!text.endsWith('|')) fail(number, 'Table rows must end with a pipe.');
  return text
    .slice(1, -1)
    .split(tablePipe)
    .map((cell) => cell.trim());
}

function fail(number, message) {
  throw new Error(`${inventory}:${number}: ${message}`);
}

function newCounts(keys) {
  return Object.fromEntries(keys.map((key) => [key, 0]));
}

function sectionTable(headers, section, number, prose, evidenceLink) {
  let type;
  let columns;
  if (headers.join('|') === 'Step|What to demonstrate in the app|Current evidence and next check') {
    type = 'checklist';
    columns = [];
  } else if (headers.join('|') === 'Electron entry|Status|Evidence and next check') {
    type = 'workflow';
    columns = ['Status'];
  } else if (
    ['Electron panel', 'Electron entry', 'Choice'].includes(headers[0]) &&
    headers.slice(1).join('|') === [...dimensionNames, 'Evidence and next check'].join('|')
  ) {
    type = 'matrix';
    columns = dimensionNames;
  } else {
    fail(number, 'Unrecognized parity inventory table header.');
  }
  if (!section.length) fail(number, 'Table is missing a section heading.');

  const report = { section, type, rows: 0 };
  if (type === 'checklist') {
    const status = prose?.text.match(summaryStatus)?.[1];
    if (!labels.includes(status)) {
      fail(prose?.number ?? number, 'Cumulative desktop acceptance must declare a valid status.');
    }
    validateEvidence(new Set([status]), prose.text, prose.number, evidenceLink);
    report.declaredStatus = status;
  } else {
    report.rowsWith = newCounts([...unresolved, 'anyUnresolved']);
    report.dimensions = Object.fromEntries(columns.map((name) => [name, newCounts(labels)]));
  }
  return { report, columns, width: headers.length, separator: false, line: number };
}

function validateEvidence(statuses, evidence, number, evidenceLink) {
  const visible = evidence.replace(inlineCode, ' ');
  if (
    statuses.has('Verified') &&
    !evidence.matchAll(links).some(({ groups }) => groups.label && evidenceLink(groups, number))
  ) {
    fail(number, 'A Verified disposition needs a local evidence link.');
  }
  if (
    ['Intentionally different', 'Deferred'].some((status) => statuses.has(status)) &&
    !reason.test(visible)
  ) {
    fail(number, 'An intentionally different or deferred disposition needs a Reason.');
  }
  if (
    ['Missing', 'Unverified', 'Deferred'].some((status) => statuses.has(status)) &&
    !followup.test(visible)
  ) {
    fail(number, 'A missing, unverified or deferred disposition needs a Next check.');
  }
}

function tallyRow(table, cells, number, evidenceLink) {
  if (cells.length !== table.width) fail(number, 'Row width differs from its table header.');
  if (!table.separator) {
    if (!cells.every((cell) => /^:?-{3,}:?$/.test(cell))) fail(number, 'Missing table separator.');
    table.separator = true;
    return;
  }
  if (cells.some((cell) => cell === '')) fail(number, 'Table cells must be explicit.');
  const { report, columns } = table;
  const statuses = new Set();
  for (const [index, name] of columns.entries()) {
    const status = cells[index + 1];
    if (!labels.includes(status)) fail(number, `Unknown ${name} status "${status}".`);
    report.dimensions[name][status]++;
    statuses.add(status);
  }
  if (columns.length) validateEvidence(statuses, cells.at(-1), number, evidenceLink);
  for (const status of unresolved) {
    if (statuses.has(status)) report.rowsWith[status]++;
  }
  if (unresolved.some((status) => statuses.has(status))) report.rowsWith.anyUnresolved++;
  report.rows++;
}

export function summarizeInventory(
  source,
  evidenceLink = (groups) => {
    const target = groups.angle ?? groups.path;
    return !target || !outsideLink.test(target);
  },
) {
  const headings = [];
  const sections = [];
  const rowTypes = newCounts(['checklist', 'workflow', 'matrix']);
  let table;
  let firstProse;
  for (const { text, number } of documentLines(source)) {
    const tableLine =
      text.startsWith('|') ||
      (table && tablePipe.test(text)) ||
      (text.endsWith('|') && tablePipe.test(text.slice(0, -1)));
    if (!tableLine) {
      if (table && table.report.rows === 0) fail(table.line, 'Table has no data rows.');
      table = undefined;
      const start = text.match(heading);
      if (start) {
        headings.length = start[1].length;
        headings[start[1].length - 1] = start[2];
        firstProse = undefined;
      } else if (text && !firstProse) {
        firstProse = { text, number };
      }
      continue;
    }
    const cells = rowCells(text, number);
    if (table) {
      tallyRow(table, cells, number, evidenceLink);
    } else {
      table = sectionTable(
        cells,
        headings.slice(1).filter(Boolean),
        number,
        firstProse,
        evidenceLink,
      );
      sections.push(table.report);
    }
  }
  if (table && table.report.rows === 0) fail(table.line, 'Table has no data rows.');
  if (sections.length === 0) fail(1, 'No inventory tables found.');
  const unresolvedRowsByType = {
    workflow: newCounts([...unresolved, 'anyUnresolved']),
    matrix: newCounts([...unresolved, 'anyUnresolved']),
  };
  for (const section of sections) {
    rowTypes[section.type] += section.rows;
    if (!section.rowsWith) continue;
    for (const [status, count] of Object.entries(section.rowsWith)) {
      unresolvedRowsByType[section.type][status] += count;
    }
  }
  return { rowTypes, unresolvedRowsByType, sections };
}

function evidenceAnchors(source) {
  const anchors = new Set();
  const used = new Set();
  for (const { text } of documentLines(source)) {
    for (const match of text.matchAll(/<a\s+(?:id|name)=["']([^"']+)["']/gi)) anchors.add(match[1]);
    const title = text.match(heading)?.[2];
    if (!title) continue;
    const slug = title
      .toLowerCase()
      .replace(/\[([^\]]+)\](?:\([^)]*\)|\[[^\]]*\])/g, '$1')
      .replace(/<[^>]+>/g, '')
      .replace(/[^\p{L}\p{M}\p{N}_ -]/gu, '')
      .replace(/ /g, '-');
    let id = slug;
    for (let suffix = 1; used.has(id); suffix++) id = `${slug}-${suffix}`;
    used.add(id);
    anchors.add(id);
  }
  return anchors;
}

function referenceKey(label) {
  return label.toLowerCase().trim().replace(/\s+/g, ' ');
}

function outside(repo, path) {
  const value = relative(repo, path);
  return value === '..' || value.startsWith('..' + sep) || isAbsolute(value);
}

function localTargetErrors(repo, from, targets) {
  const errors = [];
  const documents = new Map();
  for (const [destination, number] of targets) {
    const [path, fragment] = destination.split('#', 2);
    const diagnostic = (detail) =>
      errors.push(`${inventory}:${number}: ${detail} "${destination}".`);
    try {
      const pathname = resolve(dirname(from), decodeURIComponent(path.split('?')[0]) || from);
      if (outside(repo, pathname) || outside(repo, realpathSync(pathname))) {
        diagnostic('Link escapes the repository');
      } else if (fragment && extname(pathname).toLowerCase() === '.md') {
        if (!documents.has(pathname)) {
          documents.set(pathname, evidenceAnchors(readFileSync(pathname, 'utf8')));
        }
        if (!documents.get(pathname).has(decodeURIComponent(fragment))) {
          diagnostic('Unknown Markdown anchor');
        }
      }
    } catch (error) {
      if (error.code === 'ENOENT' || error.code === 'ENOTDIR') {
        diagnostic('Missing link target');
      } else if (error instanceof URIError) {
        diagnostic('Invalid link encoding');
      } else {
        throw error;
      }
    }
  }
  return errors;
}

export function inspectInventory(repo) {
  repo = realpathSync(repo);
  const from = resolve(repo, inventory);
  const source = readFileSync(from, 'utf8');
  const lines = documentLines(source);
  const references = new Map();
  for (const { text, number } of lines) {
    const match = text.match(definitions);
    if (!match) continue;
    const label = referenceKey(match[1]);
    if (references.has(label)) fail(number, `Duplicate reference label "${match[1]}".`);
    references.set(label, match[2] ?? match[3]);
  }

  const targetOf = (groups, number) => {
    const label = groups.reference || groups.label;
    const target = groups.angle ?? groups.path ?? references.get(referenceKey(label));
    if (!target) fail(number, `Undefined link reference "${label}".`);
    return target;
  };
  const targets = new Map();
  for (const { text, number } of lines) {
    if (definitions.test(text)) continue;
    for (const { groups } of text.matchAll(links)) {
      if (!groups.label) continue;
      const target = targetOf(groups, number);
      if (!outsideLink.test(target) && !targets.has(target)) targets.set(target, number);
    }
  }
  const errors = localTargetErrors(repo, from, targets);
  if (errors.length) throw new Error(errors.join('\n'));
  const summary = summarizeInventory(source, (groups, number) => {
    const target = targetOf(groups, number);
    if (!targets.has(target)) return false;
    const path = decodeURIComponent(target.split(/[?#]/, 1)[0]);
    return Boolean(path) && realpathSync(resolve(dirname(from), path)) !== from;
  });
  return { ...summary, localLinkTargets: targets.size };
}

function describeCounts(counts) {
  return Object.entries(counts)
    .map(([label, count]) => `${label} ${count}`)
    .join(', ');
}

function describeUnresolved(counts) {
  const { anyUnresolved, ...byLabel } = counts;
  return `${anyUnresolved} (${describeCounts(byLabel)})`;
}

function formatSummary(report) {
  const lines = [
    'Recorded Electron parity inventory',
    `Rows by type: ${describeCounts(report.rowTypes)}.`,
    'Verified records evidence for the named case. Mixed rows can appear under several dispositions.',
  ];
  for (const [type, counts] of Object.entries(report.unresolvedRowsByType)) {
    lines.push(`${type} rows with any unresolved cell: ${describeUnresolved(counts)}.`);
  }
  for (const section of report.sections) {
    lines.push(`\n${section.section.join(' / ')} — ${section.rows} ${section.type} rows`);
    if (section.declaredStatus)
      lines.push(`  Scenario status recorded in prose: ${section.declaredStatus}.`);
    if (section.rowsWith) {
      lines.push(`  Rows with any unresolved cell: ${describeUnresolved(section.rowsWith)}.`);
      for (const [name, counts] of Object.entries(section.dimensions)) {
        lines.push(`  ${name}: ${describeCounts(counts)}.`);
      }
    }
  }
  lines.push(`\nChecked ${report.localLinkTargets} distinct local link targets.`);
  return lines.join('\n');
}

if (import.meta.main) {
  try {
    const args = process.argv.slice(2);
    if (args.length === 1 && args[0] === '--help') {
      console.log('Usage: node scripts/check-electron-parity.mjs [--json]');
    } else {
      const json = args.length === 1 && args[0] === '--json';
      if (args.length && !json)
        throw new Error('Usage: node scripts/check-electron-parity.mjs [--json]');
      const report = inspectInventory(root);
      console.log(json ? JSON.stringify(report, null, 2) : formatSummary(report));
    }
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
