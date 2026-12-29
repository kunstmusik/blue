import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const app = 'apps/blue';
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

// Desktop production code has zero Node.js helper exceptions. Only the
// checked-in developer/build wrapper scripts remain listed below.
const reviewedSites = {
  // Only the standalone Maven output is staged, with no Electron or JS service.
  [app + '/packaging/stage.sh']: ['java=packages/blue-java/target/distribution'],
  // Debug discovery of the standalone Java distribution, never a JS input.
  [app + '/src/script_permission/helper.rs']: [
    '.join("../../packages/blue-java/target/distribution/blue-java.jar"),',
  ],
  [app + '/macos.sh']: [
    'node ../../rust/toolchain.mjs gpui build --locked',
    'echo "Missing executable $engine. Build @blue/engine-native or set BLUE_ENGINE_PATH to the executable" >&2',
  ],
  ['rust/dev.mjs']: [
    "import { toolchain } from './toolchain.mjs';",
    'const node = process.execPath;',
    "const parity = (...opts) => run(node, 'rust/parity/build.mjs', ...opts);",
    'node,',
    ".filter((s) => s.endsWith('.test.mjs'))",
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

export function checkDesktopDependencies(base = root) {
  const problems = [];
  const read = (path) => readFileSync(join(base, path), 'utf8');
  for (const removed of ['rust/libraries', 'apps/blue/library-bundle.sh']) {
    if (existsSync(join(base, removed))) {
      problems.push(removed + ': removed Node library helper must not exist');
    }
  }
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
    ([name, command]) =>
      name.startsWith('rust:ui') ||
      /(?:^|[\s"'=;&|<>()\\/])apps[\\/]blue(?:$|[\s"'\\/;&|<>()])/.test(command),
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

// Quarto's offline reader runs in the user's web browser. No helpers or
// arbitrary scripts are allowed alongside these fixed manual assets.
const manualScripts = new Set([
  'bootstrap/bootstrap.min.js',
  'clipboard/clipboard.min.js',
  'quarto-html/anchor.min.js',
  'quarto-html/popper.min.js',
  'quarto-html/quarto.js',
  'quarto-html/scrollable-regions/scrollable-regions.js',
  'quarto-html/tabsets/tabsets.js',
  'quarto-html/tippy.umd.min.js',
  'quarto-nav/headroom.min.js',
  'quarto-nav/quarto-nav.js',
]);
export function checkBundleContents(contents) {
  const problems = [];
  for (const [path, entry] of entries(contents, '')) {
    const asset = /^(?:Resources\/)?manual\/site_libs\/(.+)$/.exec(path);
    if (asset && entry.isFile() && manualScripts.has(asset[1])) continue;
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
