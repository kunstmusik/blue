import { readFileSync, readdirSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const app = 'apps/blue-gpui';
const host = 'rust/crates/blue-host/src';
const helper = 'rust/libraries';
const artifact = /\.(?:[cm]?[jt]s|[jt]sx|asar|node)$/i;
const artifactReference = /\.(?:[cm]?[jt]s|[jt]sx|asar)(?=$|[\s"';,)])/i;
const nodeArtifact = /^(?:node(?:js)?(?:\.exe)?|electron(?:\.exe)?|node_modules|package\.json)$/i;
const shellCommand =
  /(?:^|[\s"'#&;/=(])(?:node(?:js)?(?:\.exe)?|npx|npm|pnpm|bun|deno|tsx)(?=$|[\s"',;)])/;
const rustExecutable =
  /["'](?:[^"']*[\\/])?(?:node(?:js)?(?:\.exe)?|npx|npm|pnpm|electron)(?=["']|\s+-)/;
const processReference =
  /\b(?:Command::new\s*\([^)]*\bnode\b|process\.execPath|Runtime::discover\s*\(|\.arg\s*\(&runtime\.helper)/;
const nodeConfig = /\b(?:NODE_(?:BINARY|OPTIONS|PATH)|BLUE_LIBRARY_(?:NODE|HELPER)|node_modules)\b/;
const electronSource = /@blue\/[\w-]+|packages[/\\]+blue-[\w-]+/;

// Each reviewed statement can match once, at its current source location.
// The existing Rust/Cargo wrappers and optional library helper are the only
// desktop exceptions. Moving an exception calls for reviewing the new owner.
const reviewedSites = {
  [app + '/macos.sh']: [
    'node ../../rust/toolchain.mjs gpui build --locked',
    'echo "Missing executable $engine. Build @blue/engine-native or set BLUE_ENGINE_PATH to the executable" >&2',
    'if [ -z "$libraries" ] && [ -d ../../packages/blue-cli/node_modules/esbuild ]; then',
    'node ../../rust/libraries/build.mjs',
    'elif [ -f "$app/Resources/libraries/blue-libraries.cjs" ]; then',
  ],
  [app + '/library-bundle.sh']: ['blue-libraries.cjs'],
  [host + '/libraries.rs']: [
    'let mut command = Command::new(&runtime.node);',
    'command.arg(&runtime.helper);',
    '.env_remove("NODE_OPTIONS")',
    '.env_remove("NODE_PATH");',
    '"{detail}. Check BLUE_LIBRARY_NODE supports node:sqlite and rebuild the library helper."',
  ],
  [host + '/libraries/discovery.rs']: [
    'const HELPER: &str = "blue-libraries.cjs";',
    'let helper = match explicit("BLUE_LIBRARY_HELPER")? {',
    'return Err(Error::Configuration("Library helper unavailable. Build it with pnpm rust:libraries:build or set BLUE_LIBRARY_HELPER.".into()));',
    'let node = match explicit("BLUE_LIBRARY_NODE")? {',
    'let executable = if cfg!(windows) { "node.exe" } else { "node" };',
    '"Libraries require Node. Set BLUE_LIBRARY_NODE to the Node executable."',
  ],
  [app + '/src/workbench/libraries/worker.rs']: [
    'Source::User => (Runtime::discover()?, Profile::electron()?),',
  ],
  [app + '/src/workbench/libraries/exchange/host.rs']: [
    'Source::User => (Runtime::discover()?, Profile::electron()?),',
  ],
  [app + '/src/workbench/libraries/share/worker.rs']: [
    'Source::User => Ok((Runtime::discover()?, Profile::electron()?)),',
  ],
  ['rust/dev.mjs']: [
    "import { toolchain } from './toolchain.mjs';",
    'const node = process.execPath;',
    "const parity = (...opts) => run(node, 'rust/parity/build.mjs', ...opts);",
    'node,',
    ".filter((s) => s.endsWith('.test.mjs'))",
    '!env.BLUE_LIBRARY_HELPER &&',
    "existsSync(join(cwd, 'packages/blue-cli/node_modules/esbuild'))",
    "run(node, 'rust/libraries/build.mjs');",
    "env.BLUE_LIBRARY_HELPER = join(cwd, 'rust/target/libraries/blue-libraries.cjs');",
    'env.BLUE_LIBRARY_NODE ??= node;',
  ],
  ['rust/toolchain.mjs']: [
    "throw new Error('Usage: node rust/toolchain.mjs portable|gpui <cargo arguments>');",
  ],
  ['package.json']: [
    'node rust/dev.mjs ui',
    'node rust/dev.mjs ui-test',
    'node rust/dev.mjs ui-verify',
  ],
};

const storage = '../../packages/blue-app/src/main/unified-library/';
const data = '../../packages/blue-data/src/libraries/';
const share = '../../packages/blue-app/src/main/blueshare/';
const shared = '../../packages/blue-app/src/shared/';
const helperImports = {
  'helper.ts': [
    'node:path',
    'node:process',
    'node:util',
    data + 'library-payload-adapters',
    data + 'raw-xml-document',
    storage + 'import-export-service',
    storage + 'migration-state-store',
    shared + 'unified-library',
    storage + 'repository',
    storage + 'repository-client',
    storage + 'startup',
    './exchange',
    './recovery',
    './share',
  ],
  'exchange.ts': [
    'node:crypto',
    'node:fs',
    'node:path',
    storage + 'import-export-service',
    storage + 'repository-client',
    shared + 'unified-library',
  ],
  'recovery.ts': [
    'node:fs',
    'node:path',
    'node:sqlite',
    storage + 'recovery',
    storage + 'repository-client',
    storage + 'schema',
    storage + 'startup',
    './exchange',
  ],
  'share.ts': [
    share + 'service',
    storage + 'repository-client',
    shared + 'blueshare',
    './share-repository',
    './share-transport',
  ],
  'share-repository.ts': [
    '@blue/data',
    share + 'service',
    storage + 'repository-client',
    shared + 'unified-library',
  ],
  'share-transport.ts': ['node:http', 'node:https', share + 'transport'],
  'build.mjs': ['node:fs/promises', 'node:module', 'node:path', 'node:url'],
};

const libraryOperations = new Set([
  'getSnapshot',
  'getRoot',
  'getNode',
  'listChildren',
  'listChildrenPage',
  'searchItems',
  'getItemSummary',
  'getItemPayload',
  'createFolder',
  'createItem',
  'renameNode',
  'updateItem',
  'moveNode',
  'reorderNode',
  'duplicateNode',
  'listDescendantNodeIds',
  'deleteNode',
  'previewImport',
  'applyImport',
  'previewExport',
  'applyExport',
  'close',
  'share',
  'recoverFresh',
  'recoverBackup',
]);
const shareOperations = new Set([
  'open',
  'close',
  'account',
  'signIn',
  'signOut',
  'categories',
  'list',
  'latest',
  'detail',
  'import',
  'prepare',
  'reset',
  'publish',
  'mine',
  'remove',
]);

function* entries(base, directory, skip = () => false) {
  const children = readdirSync(join(base, directory), { withFileTypes: true });
  for (const entry of children.sort((a, b) => a.name.localeCompare(b.name, 'en'))) {
    const path = directory ? directory + '/' + entry.name : entry.name;
    if (skip(entry)) continue;
    yield [path, entry];
    if (entry.isDirectory()) yield* entries(base, path, skip);
  }
}

// This source check catches explicit dependency markers. Reviewing indirect
// calls, conditional builds and computed paths remains part of design review.
function checkLines(path, lines, problems) {
  const approved = new Set(reviewedSites[path]);
  for (const [index, line] of lines.entries()) {
    const code = line.trim();
    if (!code || /^(?:\/\/|#(?![![\]])|\*)/.test(code)) continue;
    if (approved.delete(code)) continue;
    const launch = path.endsWith('.rs') ? rustExecutable : shellCommand;
    if (
      launch.test(code) ||
      processReference.test(code) ||
      nodeConfig.test(code) ||
      electronSource.test(code) ||
      artifactReference.test(code)
    ) {
      problems.push(path + ':' + (index + 1) + ': desktop Node or JavaScript dependency: ' + code);
    }
  }
}

function checkHelper(path, source, imports, problems) {
  const name = basename(path);
  // Current helper imports are static. Flag any new dynamic resolution too.
  const moduleReferences =
    /^[ \t]*(?:import\s*|(?:import|export)\s+[^;'"]*?\bfrom\s*)['"]([^\r\n'"]+)['"]|\b(import|require)\s*\(/gm;
  for (const match of source.matchAll(moduleReferences)) {
    const specifier = match[1];
    if (!imports.includes(specifier))
      problems.push(path + ': unreviewed helper import: ' + (specifier ?? match[2] + '(...)'));
  }

  const operations =
    name === 'helper.ts' ? libraryOperations : name === 'share.ts' ? shareOperations : null;
  if (operations) {
    // The LibraryType decoder has its own cases. The same names in request
    // dispatch still require review.
    const dispatch =
      name === 'helper.ts'
        ? source.replace(
            /^function libraryType\(value: unknown\): LibraryType \{[\s\S]*?^\}/m,
            (decoder) =>
              decoder.replace(/\bcase\s+(['"])(?:instrument|udo|soundObject|effect)\1\s*:/g, ''),
          )
        : source;
    const selectors =
      /(?:\bcase\s+|\b(operation|request\.type|input\.type)\s*===?\s*)['"]([^'"]+)['"]/g;
    for (const [, selector, operation] of dispatch.matchAll(selectors)) {
      const reviewed = selector === 'input.type' ? shareOperations : operations;
      if (!reviewed.has(operation))
        problems.push(path + ': unreviewed helper operation: ' + operation);
    }
  }

  if (name === 'build.mjs') {
    for (const [, entry] of source.matchAll(/\bentryPoints\s*:\s*([^\r\n]+)/g)) {
      if (entry.trim() !== "[join(here, 'helper.ts')],")
        problems.push(path + ': unreviewed helper entry point: ' + entry.trim());
    }
    if (/\bstdin\s*:/.test(source)) problems.push(path + ': unreviewed inline helper entry point');
    const inputs = [
      'helper.ts',
      'index.ts',
      'javascript-runtime.ts',
      'service.ts',
      'transport.ts',
      'blue-libraries.cjs',
    ];
    for (const [, file] of source.matchAll(/['"]([^'"]+\.(?:[cm]?[jt]s|[jt]sx|asar|node))['"]/g)) {
      if (!inputs.includes(file))
        problems.push(path + ': unreviewed helper build input or artifact: ' + file);
    }
  }
}

export function checkDesktopDependencies(base = root) {
  const problems = [];
  const read = (path) => readFileSync(join(base, path), 'utf8');
  const skipInputs = (entry) =>
    (entry.isDirectory() &&
      ['target', '.git', 'tests', 'examples', 'benches'].includes(entry.name)) ||
    /^(?:.*[_.])?(?:tests?|test_support)\.rs$/.test(entry.name);
  for (const directory of [app, 'rust/crates']) {
    for (const [path, entry] of entries(base, directory, skipInputs)) {
      if (artifact.test(entry.name) || nodeArtifact.test(entry.name)) {
        problems.push(path + ': unexpected desktop JavaScript input or artifact');
      } else if (
        entry.isFile() &&
        /(?:\.(?:rs|sh|ps1|cmd|bat|toml|yml|yaml)|\/(?:Makefile|CMakeLists\.txt|\.cargo\/config))$/.test(
          path,
        )
      ) {
        checkLines(path, read(path).split(/\r?\n/), problems);
      }
    }
  }

  for (const [path, entry] of entries(base, helper)) {
    if (entry.isDirectory() || /\.test\.[cm]?[jt]s$/.test(entry.name)) continue;
    const imports = helperImports[entry.name];
    if (path === helper + '/' + entry.name && imports && entry.isFile()) {
      checkHelper(path, read(path), imports, problems);
    } else if (artifact.test(entry.name) || nodeArtifact.test(entry.name)) {
      problems.push(path + ': unreviewed library helper entry point or module');
    }
  }

  const dev = read('rust/dev.mjs').split(/\r?\n/);
  let desktop = true;
  const desktopLines = dev.map((line) => {
    if (line.startsWith('switch (task)')) desktop = false;
    const task = line.match(/^  case ['"]([^'"]+)['"]:/)?.[1];
    if (task) desktop = task === 'ui' || task.startsWith('ui-');
    return desktop ? line : '';
  });
  checkLines('rust/dev.mjs', desktopLines, problems);
  checkLines('rust/toolchain.mjs', read('rust/toolchain.mjs').split(/\r?\n/), problems);

  const desktopScripts = Object.entries(JSON.parse(read('package.json')).scripts).filter(
    ([name, command]) => name.startsWith('rust:ui') || /apps\/blue-gpui/.test(command),
  );
  const scriptProblems = [];
  checkLines(
    'package.json',
    desktopScripts.map(([, command]) => command),
    scriptProblems,
  );
  for (const problem of scriptProblems) {
    problems.push(
      problem.replace(
        /^package\.json:(\d+):/,
        (_, index) => 'package.json scripts.' + desktopScripts[Number(index) - 1][0] + ':',
      ),
    );
  }
  return problems;
}

export function checkBundleContents(contents) {
  const problems = [];
  for (const [path, entry] of entries(contents, '')) {
    if (path === 'Resources/libraries/blue-libraries.cjs' && entry.isFile()) continue;
    if (artifact.test(entry.name) || nodeArtifact.test(entry.name))
      problems.push(path + ': unexpected packaged JavaScript or Node artifact');
  }
  return problems;
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  if (args.length && (args.length !== 2 || args[0] !== '--bundle-contents')) {
    console.error(
      'Usage: node scripts/check-desktop-dependencies.mjs [--bundle-contents <app Contents>]',
    );
    process.exitCode = 1;
  } else {
    const problems = checkDesktopDependencies();
    if (args.length) problems.push(...checkBundleContents(resolve(args[1])));
    if (problems.length) {
      console.error(problems.join('\n'));
      console.error(
        'Review the desktop Node dependency policy in AGENTS.md before changing this baseline.',
      );
      process.exitCode = 1;
    } else {
      console.log('Desktop Node dependency boundary passed.');
    }
  }
}
