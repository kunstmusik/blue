// The fixed BSB's numeric address and exact expanded program are startup dependencies.
const outsideInstance =
  /\b(?:active|alwayson|compileorc|compilestr|create|diskin\w*|event\w*|evalstr|fout\w*|in32|inch|instr|endin|getinstance|isactive|killinstance|maxalloc|mute|nstance|nstrnum|nstrstr|pause|perf|play|prealloc|readscore|sched\w*|scoreline\w*|seed|setoption|setp|splice|subinstr\w*|system\w*|turnoff\w*|turnon|unschedule\w*|vco2init)\b/i;
const reservedOpcodes = /(?:^|\n)\s*opcode\s+(?:blueShared\w*|blueOrchestra\w*|outc)\b/i;
const literal = /"(?:[^"\\]|\\.)*"/g;
const sourceTokens = /"(?:[^"\\]|\\.)*"|\/\*[\s\S]*?\*\/|\/\/[^\r\n]*|;[^\r\n]*/g;

// Only translate the explicit, zero-argument k-rate call in a verified
// definition. Other timek forms still fail shared playback qualification.
const clockTokens = new RegExp(sourceTokens.source + String.raw`|\btimek(?=:k\([ \t]*\))`, 'g');
export function useMusicalClock(text: string): string {
  return text.replace(clockTokens, (token) => (token === 'timek' ? 'blueOrchestraClock' : token));
}

function newDependency(): never {
  throw new Error(
    'Live Orchestra cannot prove that a fixed source only addresses its own instruments.',
  );
}

function expandFixedMacros(source: string): string {
  const macros = new Map<string, { parameters: string[]; body: string }>();
  source = source.replace(
    /^\s*#define\s+(\w+)\((\w+(?:'\w+)*)\)[ \t]*#[ \t]*\r?\n([\s\S]*?)^[ \t]*#[ \t]*$/gm,
    (_, name: string, parameters: string, body: string) => {
      if (name === 'M_PI' || macros.has(name) || body.includes('#')) newDependency();
      macros.set(name, { parameters: parameters.split("'"), body });
      return '\n';
    },
  );
  source = source.replace(/^[ \t]*#undef[ \t]+(\w+)[ \t]*$/gm, (_, name: string) => {
    if (!macros.has(name)) newDependency();
    return '';
  });
  source = source.replace(/\$(\w+)\(([^\r\n()]*)\)/g, (_, name: string, values: string) => {
    const macro = macros.get(name);
    const args = values.split("'");
    if (
      !macro ||
      args.length !== macro.parameters.length ||
      args.some((arg) => !/^[\w.\s+*/%-]+$/.test(arg))
    )
      newDependency();
    return macro.body.replace(/\$(\w+)/g, (_, parameter: string) => {
      const index = macro.parameters.indexOf(parameter);
      if (index < 0) newDependency();
      return args[index]!;
    });
  });
  // Csound's built-in constant cannot introduce symbols or calls.
  source = source.replace(/\$M_PI\b/g, '3.141592653589793');
  if (/[#$]/.test(source.replace(literal, ''))) newDependency();
  return source;
}

/** Proves the expanded code has no caller of a different physical instrument. */
export function qualifyFixedCode(
  authored: string,
  scope: 'dependency' | 'bsb' | 'generic' = 'dependency',
): void {
  if (authored.length > 1_000_000 || /^[ \t]*;@blue-/m.test(authored)) newDependency();
  let source = expandFixedMacros(
    authored.replace(sourceTokens, (token) =>
      token.startsWith('"') ? token : token.replace(/[^\r\n]/g, ' '),
    ),
  );
  if (reservedOpcodes.test(source)) newDependency();
  if (
    scope === 'generic' &&
    /\b(?:[aik]?blue(?:Shared|Orchestra)\w*|opcode|endop)\b/i.test(source.replace(literal, ''))
  )
    newDependency();
  if (
    scope === 'dependency' &&
    /\b(?:p[1-9]\d*|pcount|pindex|pset)\b/.test(source.replace(literal, ''))
  ) {
    newDependency();
  }
  if (scope === 'bsb') {
    // Signed remainder keeps the destination strictly inside the public p1's
    // integral number. The local destination cannot be aliased or reassigned.
    const target =
      /(?:^|\n)[ \t]*(k\w+)\s*=\s*int\(p1\)\s*\+\s*0\.5\s*\+\s*\(\w+\s*%\s*10000\)\s*\/\s*100000[ \t]*(?=\r?\n|$)/g;
    for (const declaration of source.matchAll(target)) {
      const name = declaration[1]!;
      const use = new RegExp(`\\b${name}\\b`, 'g');
      const event = new RegExp(
        `^[ \\t]*event[ \\t]+"i"\\s*,\\s*${name}\\s*,\\s*0\\s*,\\s*-1(?=[ \\t]*,)`,
        'gm',
      );
      if ([...source.matchAll(use)].length !== 2 || [...source.matchAll(event)].length !== 1)
        newDependency();
      source = source.replace(event, '');
    }
    source = source.replace(/^[ \t]*turnoff[ \t]*$/gm, '');
  }
  if (outsideInstance.test(source.replace(literal, ''))) newDependency();
}
