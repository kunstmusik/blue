import { cpSync, lstatSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { runJavaMaven } from '../../blue-java/scripts/maven.mjs';

const distributionRoot = fileURLToPath(
  new URL('../../blue-java/target/distribution', import.meta.url),
);
const stageRoot = fileURLToPath(new URL('../dist/java', import.meta.url));

function inventory(root, prefix = '', entries = new Map()) {
  for (const name of readdirSync(join(root, prefix)).sort()) {
    const relative = join(prefix, name);
    const info = lstatSync(join(root, relative));
    if (info.isDirectory()) {
      entries.set(relative, 'directory');
      inventory(root, relative, entries);
    } else if (info.isFile()) {
      entries.set(relative, 'file');
    } else {
      throw new Error(`Expected a regular file or directory: ${join(root, relative)}`);
    }
  }
  return entries;
}

function distributionInventory(root) {
  const entries = inventory(root);
  for (const [relative, kind] of [
    ['blue-java.jar', 'file'],
    ['THIRD_PARTY_NOTICES.md', 'file'],
    ['NOTICE-BLUE-JAVA.txt', 'file'],
    ['licenses', 'directory'],
    ['pythonLib', 'directory'],
    [join('source', 'pom.xml'), 'file'],
  ]) {
    if (entries.get(relative) !== kind) {
      throw new Error(`Expected ${kind} at ${join(root, relative)}`);
    }
  }
  return entries;
}

export function verifyJavaStage(distribution = distributionRoot, stage = stageRoot) {
  const expected = distributionInventory(distribution);
  const staged = inventory(stage);
  for (const [relative, kind] of expected) {
    if (staged.get(relative) !== kind) {
      throw new Error(`Staged Java helper is missing a ${kind}: ${join(stage, relative)}`);
    }
    if (
      kind === 'file' &&
      !readFileSync(join(distribution, relative)).equals(readFileSync(join(stage, relative)))
    ) {
      throw new Error(
        `Staged Java helper differs from the Maven distribution: ${join(stage, relative)}`,
      );
    }
  }
  for (const relative of staged.keys()) {
    if (!expected.has(relative)) {
      throw new Error(`Unexpected staged Java helper entry: ${join(stage, relative)}`);
    }
  }
}

function main() {
  try {
    runJavaMaven([
      '-q',
      '-DskipTests=false',
      '-Dmaven.test.skip=false',
      'surefire:test@verify-distribution',
    ]);
    if (process.argv[2] !== '--check') {
      rmSync(stageRoot, { recursive: true, force: true });
      cpSync(distributionRoot, stageRoot, { recursive: true });
    }
    verifyJavaStage();
  } catch (error) {
    console.error(
      `Java helper staging failed. Run mvn -f packages/blue-java/pom.xml clean verify and pnpm --filter @blue/app java:stage.\n${error.message}`,
    );
    process.exitCode = 1;
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  main();
}
