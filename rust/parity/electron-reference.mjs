// Load the live Electron main-process modules and one shared copy of @blue/data.
// No browser, listening server, or native runtime is started. The caller closes Vite.
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = fileURLToPath(new URL('../../', import.meta.url));
const app = join(root, 'packages', 'blue-app');
export const data = join(root, 'packages', 'blue-data', 'src', 'index.ts');
const engineClient = join(root, 'packages', 'blue-engine-client', 'src', 'index.ts');

export async function electronReference() {
  const require = createRequire(join(app, 'package.json'));
  const { createServer } = await import(pathToFileURL(require.resolve('vite')));
  return createServer({
    root: app,
    configFile: false,
    logLevel: 'error',
    appType: 'custom',
    server: { middlewareMode: true, hmr: false, ws: false, watch: null },
    optimizeDeps: { noDiscovery: true },
    resolve: {
      alias: [
        { find: /^@blue\/data$/, replacement: data },
        { find: /^@blue\/engine-client$/, replacement: engineClient },
      ],
    },
    // Native hosts that these tools never call.
    ssr: {
      external: ['@blue/score-host', '@blue/java-runtime', '@blue/engine-native'],
    },
  });
}
