import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { createRequire, isBuiltin } from 'node:module';
import { basename, dirname, isAbsolute, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../..');
const dataSource = join(root, 'packages', 'blue-data');
const { build } = createRequire(join(root, 'packages', 'blue-cli', 'package.json'))('esbuild');

const reviewed = new Map([
  ['@rgrove/parse-xml', { version: '4.2.3', license: 'ISC', bundledLicense: 'LICENSE' }],
  ['saxes', { version: '6.0.0', license: 'ISC', sourceLicense: 'Saxes-ISC.txt' }],
  ['xmlchars', { version: '2.2.0', license: 'MIT', sourceLicense: 'Xmlchars-MIT.txt' }],
]);

// Resource types can carry script text. Their shared serializers also import
// the interpreter bindings for playback, which this storage process cannot run.
const unavailableInterpreter = {
  name: 'storage-without-project-execution',
  setup(builder) {
    builder.onResolve({ filter: /^quickjs-emscripten$/ }, ({ importer }) => {
      if (importer !== join(dataSource, 'src', 'javascript-runtime.ts')) {
        throw new Error('Unexpected interpreter import in the library helper.');
      }
      return { path: 'disabled', namespace: 'project-execution' };
    });
    builder.onLoad({ filter: /^disabled$/, namespace: 'project-execution' }, () => ({
      contents: `
        function unavailable() {
          throw new Error('Project JavaScript is unavailable in the library helper.');
        }
        export {
          unavailable as getQuickJS,
          unavailable as getQuickJSSync,
          unavailable as shouldInterruptAfterDeadline
        };
      `,
      loader: 'js',
    }));
  },
};

// Electron's Blue Share service is also used by the Node helper. Native
// Electron calls stay unavailable, even if the host request adapter is absent.
const shareHost = {
  name: 'blue-share-node-host',
  setup(builder) {
    builder.onResolve({ filter: /^electron$/ }, ({ importer }) => {
      const share = join(root, 'packages', 'blue-app', 'src', 'main', 'blueshare');
      if (
        dirname(importer) !== share ||
        !['service.ts', 'transport.ts'].includes(basename(importer))
      ) {
        throw new Error('Unexpected Electron import in the library helper.');
      }
      return { path: 'unavailable', namespace: 'share-node-host' };
    });
    builder.onLoad({ filter: /^unavailable$/, namespace: 'share-node-host' }, () => ({
      contents: `
        function unavailable() {
          throw new Error('Electron Blue Share APIs are unavailable in the library helper.');
        }
        export const net = { request: unavailable };
        export const session = { fromPartition: unavailable };
        export const shell = { openExternal: unavailable };
      `,
      loader: 'js',
    }));
  },
};

export function bundleLibrarySource(entry, outfile) {
  return build({
    ...entry,
    absWorkingDir: root,
    alias: { '@blue/data': join(dataSource, 'src', 'index.ts') },
    bundle: true,
    keepNames: true,
    platform: 'node',
    target: 'node22',
    format: 'cjs',
    legalComments: 'eof',
    metafile: true,
    write: false,
    outfile,
    plugins: [unavailableInterpreter, shareHost],
  });
}

async function npmPackageFor(path) {
  for (let dir = dirname(path); dir !== dirname(dir); dir = dirname(dir)) {
    try {
      const { name, version, license } = JSON.parse(
        await readFile(join(dir, 'package.json'), 'utf8'),
      );
      return { dir, name, version, license };
    } catch (error) {
      if (error.code !== 'ENOENT') throw error;
    }
  }
  throw new Error(`Could not identify the bundled dependency for ${path}.`);
}

async function dependencyInventory(metadata) {
  const dependencies = new Map();
  for (const output of Object.values(metadata.outputs)) {
    for (const { path } of output.imports) {
      if (!isBuiltin(path)) throw new Error(`Unbundled helper dependency: ${path}`);
    }
    for (const [path, { bytesInOutput }] of Object.entries(output.inputs)) {
      const absolutePath = isAbsolute(path) ? path : resolve(root, path);
      if (!bytesInOutput || !absolutePath.split(sep).includes('node_modules')) continue;
      const { name, version, license, dir } = await npmPackageFor(absolutePath);
      const entry = reviewed.get(name);
      if (!entry || entry.version !== version || entry.license !== license) {
        throw new Error(
          `Review the bundled dependency license for ${name}@${version} (${license}).`,
        );
      }
      dependencies.set(name, {
        name,
        version,
        license,
        licensePath: entry.sourceLicense
          ? join(root, 'LICENSES', entry.sourceLicense)
          : join(dir, entry.bundledLicense),
        notice: `${name.replace(/^@/, '').replaceAll('/', '-')}-${license}.txt`,
      });
    }
  }
  return [...dependencies.values()].sort((a, b) => a.name.localeCompare(b.name, 'en'));
}

export async function buildLibraryHelper(
  output = join(root, 'rust', 'target', 'libraries'),
  { fixtureOrigin } = {},
) {
  const outfile = join(output, 'blue-libraries.cjs');
  const { outputFiles, metafile } = await bundleLibrarySource(
    {
      entryPoints: [join(here, 'helper.ts')],
      define: {
        BLUE_SHARE_FIXTURE_ORIGIN:
          fixtureOrigin === undefined ? 'undefined' : JSON.stringify(fixtureOrigin),
      },
    },
    outfile,
  );
  const notices = join(output, 'licenses');
  const dependencies = await dependencyInventory(metafile);
  const x7Notices = join(notices, 'resources', 'blue-x7-modern');
  await Promise.all([
    mkdir(x7Notices, { recursive: true }),
    mkdir(join(notices, 'LICENSES'), { recursive: true }),
  ]);
  await Promise.all([
    copyFile(join(root, 'LICENSE'), join(notices, 'Blue-GPL-3.0-or-later.txt')),
    copyFile(join(dataSource, 'LICENSE'), join(notices, 'Blue-data-MIT.txt')),
    copyFile(
      join(dataSource, 'LICENSES', 'Apache-2.0.txt'),
      join(notices, 'LICENSES', 'Apache-2.0.txt'),
    ),
    copyFile(
      join(dataSource, 'resources', 'blue-x7-modern', 'ATTRIBUTION.md'),
      join(x7Notices, 'ATTRIBUTION.md'),
    ),
    copyFile(
      join(dataSource, 'resources', 'blue-x7-modern', 'provenance.json'),
      join(x7Notices, 'provenance.json'),
    ),
    ...dependencies.map(({ licensePath, notice }) => copyFile(licensePath, join(notices, notice))),
  ]);
  const inventory = [
    {
      name: 'Blue library helper and Electron storage',
      license: 'GPL-3.0-or-later',
      notices: ['Blue-GPL-3.0-or-later.txt'],
    },
    {
      name: '@blue/data',
      license: 'MIT AND Apache-2.0',
      notices: [
        'Blue-data-MIT.txt',
        'LICENSES/Apache-2.0.txt',
        'resources/blue-x7-modern/ATTRIBUTION.md',
        'resources/blue-x7-modern/provenance.json',
      ],
    },
    ...dependencies.map(({ name, version, license, notice }) => ({
      name,
      version,
      license,
      notice,
    })),
  ];
  await writeFile(
    join(notices, 'bundled-dependencies.json'),
    JSON.stringify(inventory, null, 2) + '\n',
  );
  await writeFile(outfile, outputFiles[0].contents);
  return outfile;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  if (process.argv.length !== 2) throw new Error(`Usage: node ${basename(process.argv[1])}`);
  console.log(await buildLibraryHelper());
}
