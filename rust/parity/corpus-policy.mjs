// First blockers only. Each entry binds a probe to its exact type/member
// and source path. New files and formerly accepted files must load.
import baseline from './corpus-baseline.json' with { type: 'json' };

export function reviewed(path, report, canonical) {
  if (report.ok) return true;
  const issue = report.diagnostics.find((item) => item.severity === 'error');
  const expected = baseline[path]?.[canonical ? 'canonical' : 'original'];
  if (!issue || !expected) return false;
  return [issue.code, issue.value ?? issue.member, issue.path].join(' ') === expected;
}

// Input is canonical writer output only. Two independent TS imports reveal
// exactly which identities were freshly allocated. Preserve every other byte,
// including authored IDs, reference text, names and strings resembling XML.
export function equivalentSave(first, second, actual) {
  if (first === actual) return true;
  const id = /(<(?:parameter|bsbObject|preset|liveObject)\b[^<>]*? uniqueId=")([^"]+)"/g;
  const values = (xml) => Array.from(xml.matchAll(id), (match) => match[2]);
  const repeat = values(second);
  const rust = values(actual);
  let index = 0;
  const aligned = first.replace(id, (original, head, value) => {
    const i = index++;
    return value === repeat[i] ? original : head + rust[i] + '"';
  });
  return index === repeat.length && index === rust.length && aligned === actual;
}
