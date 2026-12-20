import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { referenceRequire } from './reference-build.mjs';

const reference = referenceRequire('index.js');
export const scriptFile = fileURLToPath(new URL('../fixtures/scripted.blue', import.meta.url));
export const scripted = readFileSync(scriptFile, 'utf8');
export const executable = fileURLToPath(
  new URL(
    '../target/debug/blue-host' + (process.platform === 'win32' ? '.exe' : ''),
    import.meta.url,
  ),
);

export async function expected(xml, disk, runtime) {
  await reference.initializeJavaScriptRuntime();
  const project = reference.readProjectXml(xml).value;
  const session = new reference.JavaScriptSession();
  try {
    await project.processOnLoadAsync(session, runtime);
    return await (disk
      ? project.toDiskCSDAsync(session, runtime)
      : project.toCSDAsync(session, runtime));
  } finally {
    session.dispose();
  }
}
