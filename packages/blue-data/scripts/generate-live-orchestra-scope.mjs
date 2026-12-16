import { readFileSync, writeFileSync } from 'node:fs';

// Keep the native build standalone and @blue/data free of filesystem reads.
const source = new URL(
  '../../../native/blue-engine/src/csound/LiveOrchestraScope.h',
  import.meta.url,
);
const target = new URL('../src/blue-data/live-orchestra-scope.generated.ts', import.meta.url);
const header = readFileSync(source, 'utf8');
const lines = [
  '// Generated from LiveOrchestraScope.h by node packages/blue-data/scripts/generate-live-orchestra-scope.mjs',
];
for (const name of [
  'directOutputs',
  'readOnlyGlobals',
  'counterOperations',
  'externalOperations',
  'externalPrefixes',
]) {
  const list = header.split(name + '[]{')[1]?.split('};')[0];
  if (!list || /[^\s,]/.test(list.replace(/"\w+"/g, ''))) throw Error('Invalid scope list ' + name);
  const tokens = JSON.parse('[' + list + ']');
  const declaration = 'export const ' + name + " = '" + tokens.join(' ') + "';";
  lines.push(declaration.length > 100 ? declaration.replace(' = ', ' =\n  ') : declaration);
}
const code = lines.join('\n') + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8') !== code)
    throw Error('Regenerate the live Orchestra scope lists.');
} else {
  writeFileSync(target, code);
}
