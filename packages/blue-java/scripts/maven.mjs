import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const javaRoot = fileURLToPath(new URL('..', import.meta.url));

export function runJavaMaven(args) {
  execFileSync(process.platform === 'win32' ? 'mvn.cmd' : 'mvn', args, {
    cwd: javaRoot,
    stdio: 'inherit',
    shell: process.platform === 'win32',
  });
}
