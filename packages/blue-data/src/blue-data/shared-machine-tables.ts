const numberLiteral = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/;
const identifier = '[A-Za-z_](?:[A-Za-z0-9_]|<INSTR_(?:ID|NAME)>)*';
const startupDeclaration = new RegExp('^(' + identifier + ')[ \\t]+ftgen[ \\t]+(.+)$');
const voiceDeclaration = new RegExp('^(' + identifier + ')[ \\t]+ftgen(?:tmp)?[ \\t]+(.+)$');
const stringLiteral = /"(?:[^"\\\r\n]|\\[^\r\n])*"|\{\{[\s\S]*?\}\}/;
const identifierOrString = new RegExp(stringLiteral.source + '|\\b' + identifier, 'g');
const leadingOutputs = new RegExp(
  String.raw`^${identifier}(?::\w+)?(?:[ \t]*,[ \t]*${identifier}(?::\w+)?)*`,
);
const outputName = new RegExp('^' + identifier);
const maxTableSize = 1_048_576;
const voiceGenerators = new Set([2, 5, 7, 9, 10, 20, 24]);
const startupGenerators = new Set([...voiceGenerators, 1, 21]);
const startupTablePrefix = 'giBlueMachineTable_';
const tableNamespace = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
const compiledTableName = /^giBlueMachineTable_[A-Za-z0-9_]+$/;
const voiceTablePrefix = 'iMachineOwnTable';

const sourceTokens = new RegExp(
  stringLiteral.source + String.raw`|/\*[\s\S]*?\*/|(?:;|//)[^\r\n]*|\\[ \t]*\r?\n|\r?\n`,
  'g',
);

export function readMachineStatements(source: string, rejectMetadata = false): string[] {
  const statements: string[] = [];
  let statement = '';
  let start = 0;
  for (const { 0: token, index } of source.matchAll(sourceTokens)) {
    statement += source.slice(start, index);
    start = index + token.length;
    if (isString(token)) {
      statement += token;
    } else if (token.startsWith(';@blue-') && rejectMetadata) {
      throw new Error('Shared Machine source cannot declare Blue Engine metadata.');
    } else if (token.startsWith('\\')) {
      statement += ' ';
    } else if (token.startsWith('/*')) {
      // Keep physical line boundaries and prevent tokens on either side merging.
      if (!token.includes('\n')) statement += ' ';
      else {
        statements.push(statement.trim());
        statement = ' ';
      }
    } else if (token.endsWith('\n')) {
      statements.push(statement.trim());
      statement = '';
    }
  }
  statements.push((statement + source.slice(start)).trim());
  return statements;
}

function isString(token: string): boolean {
  return token.startsWith('"') || token.startsWith('{{');
}

function mapIdentifiers(line: string, map: (name: string) => string): string {
  return line.replace(identifierOrString, (name) => (isString(name) ? name : map(name)));
}

function protectGeneratedNames(line: string): string {
  return mapIdentifiers(line, (name) => {
    const lower = name.toLowerCase();
    if (
      lower.startsWith(startupTablePrefix.toLowerCase()) ||
      lower.startsWith(voiceTablePrefix.toLowerCase())
    ) {
      throw new Error('Shared Machine source uses a reserved table variable name.');
    }
    return name;
  });
}

function splitArguments(text: string): string[] {
  const args: string[] = [];
  const tokens = new RegExp(stringLiteral.source + String.raw`|[()[\],"]`, 'g');
  const stack: string[] = [];
  let start = 0;
  for (const { 0: token, index } of text.matchAll(tokens)) {
    if (token === ',' && stack.length === 0) {
      args.push(text.slice(start, index).trim());
      start = index + 1;
    } else if (token === '(' || token === '[') {
      stack.push(token);
    } else if (
      (token === ')' && stack.pop() !== '(') ||
      (token === ']' && stack.pop() !== '[') ||
      token === '"'
    ) {
      throw new Error('Shared Machine table arguments are malformed.');
    }
  }
  args.push(text.slice(start).trim());
  if (stack.length || args.some((arg) => !arg))
    throw new Error('Shared Machine table arguments are malformed.');
  return args;
}

function literalNumber(value: string | undefined): number {
  if (value === undefined || !numberLiteral.test(value)) return NaN;
  const number = Number(value);
  return Number.isFinite(number) ? number : NaN;
}

function tableArguments(text: string, startup: boolean) {
  const args = splitArguments(text);
  const number = literalNumber(args[0]);
  const time = literalNumber(args[1]);
  const length = literalNumber(args[2]);
  const generator = Math.abs(literalNumber(args[3]));
  if (number !== 0 || time !== 0)
    throw new Error('Shared Machine tables require automatic numbering and a zero start time.');
  if (
    !Number.isInteger(generator) ||
    !(startup ? startupGenerators : voiceGenerators).has(generator)
  )
    throw new Error('Shared Machine table uses an unsupported generator.');
  const file = generator === 1;
  if (
    !Number.isInteger(length) ||
    Math.abs(length) > maxTableSize ||
    (!startup && length <= 0) ||
    (startup && length === 0 && !file)
  ) {
    throw new Error('Shared Machine table length must be a bounded integer.');
  }
  if (args.length < 5) throw new Error('Shared Machine table requires generator arguments.');
  return { args, generator, file, length };
}

export function readCompiledMachineTables(startup: string) {
  return startup
    .split('\n')
    .filter(Boolean)
    .map((line) => {
      const declaration = startupDeclaration.exec(line);
      if (!declaration || !compiledTableName.test(declaration[1]!))
        throw new Error('Shared Machine table binding is invalid.');
      return { line, name: declaration[1]!, args: splitArguments(declaration[2]!) };
    });
}

export function sameMachineSampleArguments(left: readonly string[], right: readonly string[]) {
  return (
    left.length === right.length && left.every((arg, index) => index === 4 || arg === right[index])
  );
}

export function readReplaceableMachineSample(args: readonly string[]) {
  if (Math.abs(literalNumber(args[3])) !== 1 || literalNumber(args[6]) !== 0) return undefined;
  const file = readTableFile(args);
  const channel = literalNumber(args[7]);
  if (
    !file ||
    !isReplaceableMachineSamplePath(file.path) ||
    !Number.isSafeInteger(channel) ||
    channel < 0
  )
    return undefined;
  return { ...file, channel };
}

export function isReplaceableMachineSamplePath(path: string) {
  return path.length > 0 && !/["\\<>$#\p{Cc}\u2028\u2029]/u.test(path);
}

export function hasMachineStartupTableDependency(
  args: readonly string[],
  changedTables: ReadonlySet<string>,
) {
  return Math.abs(literalNumber(args[3])) === 24 && changedTables.has(args[4] ?? '');
}

export function machineSampleGlobalName(table: string, namespace: string) {
  if (!compiledTableName.test(table) || !tableNamespace.test(namespace))
    throw new Error('Shared Machine sample namespace is invalid.');
  return table + '_sample_' + namespace;
}

export function bindMachineTableAliases(body: string, aliases: Readonly<Record<string, string>>) {
  return mapIdentifiers(body, (name) => {
    if (!Object.hasOwn(aliases, name)) return name;
    const alias = aliases[name]!;
    if (!compiledTableName.test(name) || !compiledTableName.test(alias))
      throw new Error('Shared Machine sample binding is invalid.');
    return alias;
  });
}

function readTableFile(args: readonly string[]) {
  const literal = args[4];
  const skipSeconds = literalNumber(args[5]);
  const format = literalNumber(args[6]);
  if (
    !literal ||
    !/^"(?:[^"\\<>]|\\["\\])+"$/.test(literal) ||
    Array.from(literal).some((character) => character.charCodeAt(0) < 32) ||
    !(skipSeconds >= 0) ||
    args.length !== 8
  ) {
    throw new Error(
      'Shared Machine startup GEN01 requires a literal filename and nonnegative skip time.',
    );
  }
  // The file determines the table length in this mode. A fixed length can
  // intentionally produce silence after EOF. Raw formats need other metadata.
  return literalNumber(args[2]) === 0 && format >= 0
    ? { path: literal.slice(1, -1).replace(/\\(["\\])/g, '$1'), skipSeconds }
    : undefined;
}

/**
 * Expands Machine-owned startup table names and lowers voice table allocations.
 * Startup permits standalone table declarations and literal generator arguments.
 * A GEN24 startup table can read an earlier table declared by the same Machine.
 * A voice table can be modified by tableiw addressing that allocation directly.
 * The native compiler validates the final operands and allocation lifetimes.
 * @param globalOrc - Widget-expanded Global Orchestra text for the Machine.
 * @param body - Widget-expanded private Machine instrument text.
 * @param namespace - Stable, unique identifier for the owner within this startup.
 * @returns Namespaced startup orchestra, private voice body and deferred GEN01 input files.
 * @throws For unsupported generators, arguments, source declarations or mutable table targets.
 */
export function compileMachineTables(
  globalOrc: string,
  body: string,
  namespace: string,
): { startup: string; body: string; files: { path: string; skipSeconds: number }[] } {
  if (!tableNamespace.test(namespace))
    throw new Error('Shared Machine table namespace is invalid.');
  const startupNames = new Map<string, string>();
  const files: { path: string; skipSeconds: number }[] = [];
  const startup = readMachineStatements(globalOrc, true)
    .flatMap((source) => {
      const line = protectGeneratedNames(source);
      if (!line) return [];
      const declaration = startupDeclaration.exec(line);
      if (!declaration || !declaration[1]!.startsWith('gi'))
        throw new Error(
          'Shared Machine startup requires standalone i-rate global ftgen declarations.',
        );
      const name = declaration[1]!;
      if (startupNames.has(name))
        throw new Error('Shared Machine startup table ' + name + ' is declared more than once.');
      if (startupNames.size >= 64) throw new Error('Shared Machine has too many startup tables.');
      const { args, generator, file } = tableArguments(declaration[2]!, true);
      if (file) {
        const input = readTableFile(args);
        if (input) files.push(input);
      }
      for (let index = file ? 5 : 4; index < args.length; index++) {
        const argument = args[index]!;
        if (generator === 24 && index === 4) {
          const sourceTable = startupNames.get(argument);
          if (!sourceTable)
            throw new Error(
              'Shared Machine startup GEN24 must read an earlier table owned by this Machine.',
            );
          args[index] = sourceTable;
        } else if (!Number.isFinite(literalNumber(argument))) {
          throw new Error('Shared Machine startup table arguments must be finite constants.');
        }
      }
      const installed = startupTablePrefix + namespace + '_' + startupNames.size;
      startupNames.set(name, installed);
      return [installed + ' ftgen ' + args.join(', ')];
    })
    .join('\n');

  const voiceNames = new Map<string, { handle: string; length: number }>();
  const voiceLines = readMachineStatements(body, true).map(protectGeneratedNames);
  const declaredVoiceTables = new Set(
    voiceLines.flatMap((line) => {
      const declaration = voiceDeclaration.exec(line);
      return declaration ? [declaration[1]!] : [];
    }),
  );
  const voice = voiceLines.map((line) => {
    const declaration = voiceDeclaration.exec(line);
    if (declaration) {
      const name = declaration[1]!;
      if (!/^g?i.+$/.test(name) || voiceNames.has(name) || startupNames.has(name))
        throw new Error('Shared Machine voice table must have a distinct i-rate destination.');
      if (voiceNames.size >= 8)
        throw new Error('Shared Machine voice has too many temporary tables.');
      const { args, length } = tableArguments(declaration[2]!, false);
      const handle = voiceTablePrefix + voiceNames.size;
      const rewritten = args.map((arg) => mapIdentifiers(arg, rewriteName));
      voiceNames.set(name, { handle, length });
      return handle + ' ftgentmp ' + rewritten.join(', ');
    }
    const statement = line.replace(/^\w+:[ \t]+/, '');
    const write = /^tableiw\b/.exec(statement);
    if (write) {
      const args = splitArguments(statement.slice(write[0].length));
      const table = voiceNames.get(args[2] ?? '');
      if (args.length !== 3 || !table)
        throw new Error(
          'Shared Machine tableiw must write directly to a table allocated by this voice.',
        );
      const index = literalNumber(args[1]);
      if (!Number.isInteger(index) || index < 0 || index >= table.length)
        throw new Error(
          'Shared Machine tableiw requires a literal index within the private table.',
        );
    }
    const outputs = leadingOutputs.exec(statement)?.[0];
    for (const output of outputs?.split(',') ?? []) {
      const destination = outputName.exec(output.trim())?.[0];
      if (destination && voiceNames.has(destination))
        throw new Error('Shared Machine voice table handles cannot be reassigned.');
    }
    return mapIdentifiers(line, rewriteName);
  });
  return { startup, body: voice.join('\n'), files };

  function rewriteName(name: string): string {
    const voiceTable = voiceNames.get(name);
    if (!voiceTable && declaredVoiceTables.has(name))
      throw new Error('Shared Machine voice table is used before its allocation.');
    return voiceTable?.handle ?? startupNames.get(name) ?? name;
  }
}
