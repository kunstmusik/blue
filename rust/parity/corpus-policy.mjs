// First blockers only. New files must load unless explicitly reviewed.
// Compare TypeScript's canonical form separately to isolate migration gaps.
import baseline from './corpus-baseline.json' with { type: 'json' };

const paths = {
  legacyZoom: '/blueData/soundObject[1]/pixelSecond[1]',
  rootTempo: '/blueData/tempo[1]',
  scoreTempo: '/blueData/score[1]/tempo[1]',
  canonicalAccepted: '/blueData/score[1]/tempo[1]',
};
const known = new Map(
  Object.entries(baseline).flatMap(([group, names]) => names.map((name) => [name, group])),
);

export function reviewed(path, report, canonical) {
  if (report.ok) return true;
  const issue = report.diagnostics.find((item) => item.severity === 'error');
  const group = known.get(path);
  if (!issue || !group) return false;
  if (group === 'limit') return issue.code === 'syntax' && issue.message === 'nodes limit reached';
  if (issue.code !== 'member') return false;
  if (canonical)
    return (
      group !== 'canonicalAccepted' && issue.path === '/blueData/score[1]/timeState[1]/timeUnit[1]'
    );
  return issue.path === paths[group];
}
