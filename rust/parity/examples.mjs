// Deduplicate original bytes across both licensed example trees.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../', import.meta.url));

export async function visitExamples(inspect) {
  const unique = new Map();
  const rows = [];
  for (const tree of ['examples', 'packages/blue-app/assets/examples']) {
    const directory = join(root, tree);
    const files = readdirSync(directory, { recursive: true, withFileTypes: true })
      .filter((entry) => entry.isFile() && entry.name.endsWith('.blue'))
      .map((entry) => relative(directory, join(entry.parentPath, entry.name)).split(sep).join('/'))
      .sort();
    assert.ok(files.length >= 67, 'example coverage decreased in ' + tree);
    for (const name of files) {
      const path = tree + '/' + name;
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
