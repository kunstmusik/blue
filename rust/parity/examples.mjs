// Deduplicate original bytes across both licensed example trees.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = fileURLToPath(new URL('../../', import.meta.url));

const minimumPathsPerTree = 67;

export async function visitExamples(inspect, root = repoRoot) {
  const inventories = ['examples', 'packages/blue-app/assets/examples'].map((tree) => {
    const paths = readdirSync(join(root, tree), { recursive: true, withFileTypes: true })
      .filter((entry) => entry.isFile() && entry.name.endsWith('.blue'))
      .map((entry) => relative(root, join(entry.parentPath, entry.name)).split(sep).join('/'))
      .sort();
    return { tree, paths };
  });
  const shortTrees = inventories.filter(({ paths }) => paths.length < minimumPathsPerTree);
  if (shortTrees.length) {
    const present = new Set(inventories.flatMap(({ paths }) => paths));
    const manifest = JSON.parse(
      readFileSync(new URL('./generation-manifest.json', import.meta.url), 'utf8'),
    );
    const missing = manifest
      .flatMap(({ paths }) => paths)
      .filter((path) => !present.has(path))
      .sort();
    assert.fail(
      [
        ...shortTrees.map(
          ({ tree, paths }) =>
            `example coverage decreased in ${tree} (${paths.length}/${minimumPathsPerTree} paths)`,
        ),
        ...missing.map((path) => path + ': missing example'),
      ].join('\n'),
    );
  }

  const unique = new Map();
  const rows = [];
  for (const { paths } of inventories) {
    for (const path of paths) {
      const bytes = readFileSync(join(root, path));
      const sha256 = createHash('sha256').update(bytes).digest('hex');
      if (!unique.has(sha256)) {
        try {
          unique.set(sha256, await inspect(bytes.toString('utf8')));
        } catch (cause) {
          throw new Error(path, { cause });
        }
      }
      assert.ok(readFileSync(join(root, path)).equals(bytes), path + ' source changed');
      const result = unique.get(sha256);
      rows.push({ path, sha256, ...result });
    }
  }
  return { rows, unique };
}
