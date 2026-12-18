import { parseArgs } from 'node:util';

const categories = [
  'all',
  'timing',
  'project',
  'midi',
  'score',
  'orchestra',
  'playback',
  'blue-x7',
  'resources',
];
const targets = ['native', 'node', 'chromium'];

export function selection(args) {
  const { values, tokens } = parseArgs({
    args,
    tokens: true,
    options: {
      category: { type: 'string', default: 'all' },
      fixture: { type: 'string' },
      target: { type: 'string', default: 'all' },
      measure: { type: 'boolean' },
      dev: { type: 'boolean' },
    },
  });
  if (new Set(tokens.map((t) => t.name)).size !== tokens.length)
    throw new Error('Duplicate option');
  const { category, fixture, target, measure, dev } = values;
  if (!categories.includes(category)) throw new Error('Unknown category: ' + category);
  if (target !== 'all' && !targets.includes(target)) throw new Error('Unknown target: ' + target);
  if (fixture !== undefined && !fixture.trim()) throw new Error('Empty fixture');
  if (dev && target !== 'node') throw new Error('--dev requires --target node');
  const query = fixture?.trim().toLowerCase() ?? '';
  return {
    full: category === 'all' && target === 'all' && fixture === undefined,
    targets: target === 'all' ? targets : [target],
    measure,
    dev,
    timing: category === 'all' || category === 'timing',
    projects: !['timing', 'resources'].includes(category),
    resources: category === 'all' || category === 'resources',
    matches(family, name) {
      const inCategory =
        category === 'all' ||
        category === family ||
        (category === 'midi' && /\bmidi\b/i.test(name));
      return inCategory && name.toLowerCase().includes(query);
    },
  };
}

export function checkCounts(counts) {
  if (!Object.values(counts).some(Boolean)) throw new Error('No fixtures matched the selection');
}

// Preserve the independent ID allocation check and a successful initial load
// before rejection-only selections. Never let setup turn a miss into a pass.
export function selectProjects(fixtures, matches) {
  const selected = fixtures.filter(({ family, name }) => matches(family, name));
  if (!selected.length) return [];
  const prerequisites = new Set(['sparse', 'fresh sparse', 'canonical']);
  const included = new Set(selected);
  return fixtures.filter((f) => included.has(f) || prerequisites.has(f.name));
}

// Labels and ID prefixes are absolute positions in the full corpus.
export function selectResources(inputs, matches) {
  const fixtures = [];
  let index = 0;
  for (const origin of ['disk', 'library', 'blueShare']) {
    for (const [kind, xml, reject = false] of inputs) {
      const label = origin + ' ' + kind + ' ' + index;
      const source = { kind, origin, label, idPrefix: 'item-' + index++ };
      if (matches('resources', label)) fixtures.push({ source, xml, reject });
    }
  }
  return fixtures;
}
