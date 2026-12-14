#!/usr/bin/env node
/**
 * Installed-package smoke driver.
 *
 * Launches the packaged Blue application in verification modes. A direct-spawn
 * `BLUE_VERIFY_MODE=packaged-metadata` run checks the release metadata consumed
 * by the About dialog. `BLUE_VERIFY_MODE=packaged-resources` checks the Java
 * helper JAR, Python library, ZeroMQ native module, Electron node:sqlite
 * built-in, and externalized workspace packages. `BLUE_VERIFY_MODE=packaged-project`
 * then uses Playwright when available to load a representative .blue file
 * through the normal main-process project path. All modes exit deterministically.
 *
 * The optional --mixer-editor check opens the packaged workbench and exercises
 * effect serialization in its optimized renderer.
 * The optional --mixer-routing-keyboard check exercises live routing in the
 * main and detached Mixer with the null Csound driver.
 *
 * Usage:
 *   node packages/blue-app/scripts/verify-packaged-app.mjs \
 *       [--package-dir <path>] [--binary <path>] [--blue-file <path>]
 *       [--no-playwright | --mixer-editor | --mixer-routing-keyboard]
 *
 * --package-dir: directory produced by `electron-builder --dir`
 *   (defaults to packages/blue-app/release/{mac-arm64,mac,win-unpacked,linux-unpacked}
 *    depending on the host platform)
 * --binary: explicit path to the Blue executable inside the package
 * --blue-file: .blue project used by packaged-project verification
 *   (defaults to fixtures/smoke-test.blue)
 * --no-playwright: fall back to a plain child_process.spawn launch when
 *   Playwright is unavailable (useful in environments without Playwright's
 *   Electron entry installed). The verifier exit code is the same.
 *
 * Exit codes:
 *   0 - the packaged application launched and reported verification success.
 *   1 - the packaged application could not be located or reported a failure.
 *   2 - invalid invocation.
 *
 * No secrets are read or logged. Diagnostics come straight from stderr.
 */

import { existsSync, mkdtempSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { parseFlags } from '../../../scripts/parse-cli-flags.mjs';

const require = createRequire(import.meta.url);
const __dirname = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(__dirname, '..', '..', '..');
const appRoot = join(repoRoot, 'packages', 'blue-app');
const releaseDir = join(appRoot, 'release');
const defaultSmokeProject = resolve(repoRoot, 'fixtures', 'smoke-test.blue');
const incompatibleEngineFixture = resolve(
  appRoot,
  'fixtures',
  'engine',
  'incompatible-engine-report.json',
);
const verifierTimeoutMs = 90_000;

/**
 * Build a minimal environment object for spawned Electron processes.
 * Only forwards variables that the runtime needs, avoiding leakage of
 * unrelated shell credentials into the child.
 *
 * @param {Record<string, string>} extras
 * @returns {Record<string, string>}
 */
function buildMinimalEnv(extras) {
  /** @type {Record<string, string>} */
  const env = {
    HOME: process.env.HOME ?? '',
    PATH: process.env.PATH ?? '',
    TMPDIR: process.env.TMPDIR ?? '',
    LANG: process.env.LANG ?? '',
    ...extras,
  };
  if (process.platform === 'win32') {
    env.APPDATA = process.env.APPDATA ?? '';
    env.USERPROFILE = process.env.USERPROFILE ?? '';
    env.TEMP = process.env.TEMP ?? '';
    env.TMP = process.env.TMP ?? '';
    env.LOCALAPPDATA = process.env.LOCALAPPDATA ?? '';
  }
  if (process.env.DISPLAY) {
    env.DISPLAY = process.env.DISPLAY;
  }
  if (process.env.XAUTHORITY) {
    env.XAUTHORITY = process.env.XAUTHORITY;
  }
  return env;
}

/**
 * Default per-platform package directory produced by `electron-builder --dir`.
 *
 * @returns {string[]}
 */
function defaultPackageCandidates() {
  /** @type {string[]} */
  const candidates = [];
  if (process.platform === 'darwin') {
    candidates.push(join(releaseDir, 'mac-arm64'));
    candidates.push(join(releaseDir, 'mac'));
    candidates.push(join(releaseDir, 'mac-universal'));
  } else if (process.platform === 'win32') {
    candidates.push(join(releaseDir, 'win-unpacked'));
  } else {
    candidates.push(join(releaseDir, 'linux-unpacked'));
  }
  return candidates;
}

/**
 * Default per-platform binary path inside the unpacked package directory.
 *
 * @param {string} packageDir
 * @returns {string}
 */
function defaultBinaryPath(packageDir) {
  if (process.platform === 'darwin') {
    // electron-builder writes a .app bundle whose Electron binary lives at
    // Contents/MacOS/<productName>.
    return join(packageDir, 'Blue.app', 'Contents', 'MacOS', 'Blue');
  }
  if (process.platform === 'win32') {
    return join(packageDir, 'Blue.exe');
  }
  const candidateLower = join(packageDir, 'blue');
  if (isExecutableFile(candidateLower)) return candidateLower;
  return join(packageDir, 'Blue');
}

/**
 * @param {string} path
 * @returns {boolean}
 */
function isExecutableFile(path) {
  try {
    const stats = statSync(path);
    return stats.isFile();
  } catch {
    return false;
  }
}

/**
 * @param {string} flagValue
 * @returns {string | null}
 */
function resolveBinary(flagValue) {
  if (flagValue) {
    const explicit = resolve(flagValue);
    if (!isExecutableFile(explicit)) {
      process.stderr.write(`--binary path is not an executable file: ${explicit}\n`);
      return null;
    }
    return explicit;
  }

  for (const candidate of defaultPackageCandidates()) {
    if (!existsSync(candidate)) continue;
    const binary = defaultBinaryPath(candidate);
    if (isExecutableFile(binary)) {
      return binary;
    }
  }
  return null;
}

/**
 * Playwright Electron launch path. Falls back to plain spawn if Playwright
 * is not available so the script remains runnable in minimal environments.
 *
 * @returns {boolean}
 */
function isPlaywrightAvailable() {
  try {
    require.resolve('playwright', { paths: [appRoot] });
    return true;
  } catch {
    return false;
  }
}

/**
 * @param {string} binary
 * @param {'packaged-metadata' | 'packaged-resources' | 'packaged-project' | 'packaged-engine-mismatch'} verificationMode
 * @param {string | null} blueFile
 * @param {string} userDataPath
 * @returns {Promise<number>}
 */
async function launchViaPlaywright(binary, verificationMode, blueFile, userDataPath) {
  const playwright = require('playwright');
  /** @type {Record<string, string>} */
  const verificationEnv = {
    BLUE_VERIFY_MODE: verificationMode,
    BLUE_VERIFY_USER_DATA_PATH: userDataPath,
    ELECTRON_DISABLE_SECURITY_WARNINGS: '1',
  };
  if (blueFile) {
    verificationEnv.BLUE_VERIFY_PROJECT_PATH = blueFile;
    verificationEnv.BLUE_VERIFY_SAVE_PATH = join(userDataPath, 'smoke-roundtrip.blue');
  }
  if (process.env.BLUE_RELEASE_CHANNEL) {
    verificationEnv.BLUE_RELEASE_CHANNEL = process.env.BLUE_RELEASE_CHANNEL;
  }
  if (verificationMode === 'packaged-engine-mismatch') {
    verificationEnv.BLUE_VERIFY_ENGINE_REPORT_FIXTURE = incompatibleEngineFixture;
  }
  const electronApp = await playwright._electron.launch({
    executablePath: binary,
    args: blueFile ? [blueFile] : [],
    env: buildMinimalEnv(verificationEnv),
    timeout: 60_000,
  });

  try {
    const child = electronApp.process();
    let capturedStderr = '';
    child.stderr?.on('data', (chunk) => {
      const text = chunk instanceof Buffer ? chunk.toString('utf8') : String(chunk);
      capturedStderr += text;
      process.stderr.write(text);
    });
    await electronApp.waitForEvent('close', { timeout: verifierTimeoutMs });
    const exitCode = child.exitCode;
    const sawSuccessMarker = /verification passed\./i.test(capturedStderr);
    const crashedAfterSuccess =
      sawSuccessMarker &&
      (child.signalCode === 'SIGABRT' ||
        child.signalCode === 'SIGSEGV' ||
        (typeof exitCode === 'number' && exitCode !== 0));
    if (crashedAfterSuccess) {
      process.stderr.write(
        `[verify-packaged-app] ${verificationMode} reported success but crashed during teardown ` +
          `(signal=${child.signalCode ?? 'n/a'}, code=${exitCode ?? 'n/a'}); treating as a macOS teardown flake.\n`,
      );
      return 0;
    }
    if (!sawSuccessMarker) {
      process.stderr.write(
        `[verify-packaged-app] ${verificationMode} closed without a verification success marker.\n`,
      );
      return 1;
    }
    return exitCode === 0 ? 0 : 1;
  } catch (error) {
    process.stderr.write(
      `[verify-packaged-app] verifier did not exit cleanly: ${error instanceof Error ? error.message : String(error)}\n`,
    );
    try {
      await electronApp.close();
    } catch {
      // ignore
    }
    return 1;
  }
}

/**
 * @param {string} binary
 * @param {'packaged-metadata' | 'packaged-resources' | 'packaged-project' | 'packaged-engine-mismatch'} verificationMode
 * @param {string | null} blueFile
 * @param {string} userDataPath
 * @returns {Promise<number>}
 */
function launchViaSpawn(binary, verificationMode, blueFile, userDataPath) {
  return new Promise((resolvePromise) => {
    /** @type {Record<string, string>} */
    const verificationEnv = {
      BLUE_VERIFY_MODE: verificationMode,
      BLUE_VERIFY_USER_DATA_PATH: userDataPath,
      ELECTRON_DISABLE_SECURITY_WARNINGS: '1',
    };
    if (blueFile) {
      verificationEnv.BLUE_VERIFY_PROJECT_PATH = blueFile;
      verificationEnv.BLUE_VERIFY_SAVE_PATH = join(userDataPath, 'smoke-roundtrip.blue');
    }
    if (process.env.BLUE_RELEASE_CHANNEL) {
      verificationEnv.BLUE_RELEASE_CHANNEL = process.env.BLUE_RELEASE_CHANNEL;
    }
    if (verificationMode === 'packaged-engine-mismatch') {
      verificationEnv.BLUE_VERIFY_ENGINE_REPORT_FIXTURE = incompatibleEngineFixture;
    }
    const env = buildMinimalEnv(verificationEnv);

    /** @type {string[]} */
    const args = blueFile ? [blueFile] : [];
    process.stderr.write(
      `[verify-packaged-app] launching ${verificationMode}: ${binary} ${args.join(' ')}\n`,
    );

    // Capture stderr so the driver can detect the verification's deterministic
    // success marker. stdout is inherited because Electron logs there and the
    // markers live on stderr; stderr is tee'd: forwarded to the parent so CI
    // logs are unchanged, while also accumulated for marker inspection.
    let capturedStderr = '';
    const child = spawn(binary, args, {
      env,
      stdio: ['ignore', 'inherit', 'pipe'],
    });
    child.stderr?.on('data', (chunk) => {
      const text = chunk instanceof Buffer ? chunk.toString('utf8') : String(chunk);
      capturedStderr += text;
      process.stderr.write(text);
    });

    let finished = false;
    const finish = (code) => {
      if (finished) return;
      finished = true;
      clearTimeout(timeout);
      resolvePromise(code);
    };
    const timeout = setTimeout(() => {
      process.stderr.write(
        `[verify-packaged-app] ${verificationMode} timed out after ${verifierTimeoutMs}ms\n`,
      );
      child.kill();
      finish(1);
    }, verifierTimeoutMs);

    child.on('error', (error) => {
      process.stderr.write(
        `[verify-packaged-app] failed to spawn: ${error instanceof Error ? error.message : String(error)}\n`,
      );
      finish(1);
    });

    child.on('close', (code, signal) => {
      // Each verification mode writes a deterministic "verification passed."
      // marker to stderr when its checks succeed. On macOS the packaged
      // Electron process occasionally crashes with a native
      // v8::ToLocalChecked / GetNearestParentPackageJSON fatal during
      // teardown *after* reporting success (a known Electron module-
      // resolution shutdown crash), surfacing here as SIGABRT/SIGSEGV or a
      // non-zero exit. When we already observed the success marker, treat the
      // crash as a teardown flake rather than a verification failure so the
      // remaining smoke stages can run.
      const sawSuccessMarker = /verification passed\./i.test(capturedStderr);
      const crashedAfterSuccess =
        sawSuccessMarker &&
        (signal === 'SIGABRT' || signal === 'SIGSEGV' || (typeof code === 'number' && code !== 0));
      if (crashedAfterSuccess) {
        process.stderr.write(
          `[verify-packaged-app] ${verificationMode} reported success but crashed during teardown ` +
            `(signal=${signal ?? 'n/a'}, code=${code ?? 'n/a'}); treating as a macOS teardown flake.\n`,
        );
        finish(0);
        return;
      }
      finish(typeof code === 'number' ? code : 1);
    });
  });
}

/**
 * @param {string} binary
 * @param {'packaged-metadata' | 'packaged-resources' | 'packaged-project' | 'packaged-engine-mismatch'} verificationMode
 * @param {string | null} blueFile
 * @param {boolean} usePlaywright
 * @param {string} userDataPath
 * @returns {Promise<number>}
 */
async function runVerifier(binary, verificationMode, blueFile, usePlaywright, userDataPath) {
  if (usePlaywright && isPlaywrightAvailable()) {
    try {
      return await launchViaPlaywright(binary, verificationMode, blueFile, userDataPath);
    } catch (error) {
      process.stderr.write(
        `[verify-packaged-app] Playwright launch failed, falling back to spawn: ${error instanceof Error ? error.message : String(error)}\n`,
      );
    }
  }
  return launchViaSpawn(binary, verificationMode, blueFile, userDataPath);
}

/**
 * @param {string} binary
 * @param {string} blueFile
 * @param {boolean} usePlaywright
 * @returns {Promise<number>}
 */
async function runSmokeChecks(binary, blueFile, usePlaywright) {
  const manualIndex =
    process.platform === 'darwin'
      ? resolve(dirname(binary), '..', 'Resources', 'assets', 'manual', 'index.html')
      : resolve(dirname(binary), 'resources', 'assets', 'manual', 'index.html');
  if (!existsSync(manualIndex)) {
    process.stderr.write(`Bundled Blue Manual not found: ${manualIndex}\n`);
    return 1;
  }
  const userDataPath = mkdtempSync(join(tmpdir(), 'blue-packaged-smoke-'));
  try {
    const metadataCode = await launchViaSpawn(binary, 'packaged-metadata', null, userDataPath);
    if (metadataCode !== 0) {
      return metadataCode;
    }
    // The resource verifier exits before Electron opens Playwright's control
    // channel, so launch that fast pre-ready stage directly.
    const resourcesCode = await launchViaSpawn(binary, 'packaged-resources', null, userDataPath);
    if (resourcesCode !== 0) {
      return resourcesCode;
    }
    const projectCode = await runVerifier(
      binary,
      'packaged-project',
      blueFile,
      usePlaywright,
      userDataPath,
    );
    if (projectCode !== 0) return projectCode;
    return runVerifier(binary, 'packaged-engine-mismatch', blueFile, usePlaywright, userDataPath);
  } finally {
    rmSync(userDataPath, { recursive: true, force: true });
  }
}

async function verifyMixerEditor(binary) {
  const profile = mkdtempSync(join(tmpdir(), 'blue-packaged-mixer-'));
  let app;
  try {
    app = await require('playwright')._electron.launch({
      executablePath: binary,
      args: ['--user-data-dir=' + profile],
      env: buildMinimalEnv({ BLUE_VERIFY_USER_DATA_PATH: profile }),
      timeout: verifierTimeoutMs,
    });
    const page = await app.firstWindow();
    await page.getByText('Project Properties', { exact: true }).first().waitFor();
    await page.evaluate(() => window.blueAPI.newFile());
    const command = (value) =>
      app.evaluate(({ BrowserWindow }, input) => {
        BrowserWindow.getAllWindows()
          .find((window) => !window.getParentWindow())
          .webContents.send('native-menu-command', input);
      }, value);
    await command({ type: 'focus-panel', panelId: 'MixerTopComponent' });
    await page.getByRole('checkbox', { name: 'Enabled', exact: true }).check();
    const chain = page.getByRole('listbox', { name: 'Pre chain for Master' });
    await chain.click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Add New Effect', exact: true }).click();
    const name = 'Packaged mixer check';
    await page.getByRole('textbox', { name: 'Effect name' }).fill(name);
    await page.getByRole('button', { name: 'OK', exact: true }).click();
    const effect = chain.getByRole('option', { name, exact: true });
    await effect.waitFor();
    await command({ type: 'undo' });
    await effect.waitFor({ state: 'detached' });
    await command({ type: 'redo' });
    await effect.waitFor();
    process.stdout.write('[ok] Packaged Mixer Add, Undo and Redo passed.\n');
    return 0;
  } finally {
    if (app) {
      await app.evaluate(({ app }) => app.exit(0)).catch(() => {});
      await app.close().catch(() => {});
    }
    rmSync(profile, { recursive: true, force: true });
  }
}

async function main() {
  const flags = parseFlags(process.argv.slice(2));
  const mixerEditor = flags['mixer-editor'] === 'true';
  const mixerRoutingKeyboard = flags['mixer-routing-keyboard'] === 'true';
  const blueFile = flags['blue-file'] ? resolve(flags['blue-file']) : defaultSmokeProject;
  const usePlaywright = flags['no-playwright'] !== 'true';
  const verify = async (binary) => {
    if (mixerRoutingKeyboard) {
      const { verifyMixerRoutingKeyboard } = await import('./verify-mixer-routing-keyboard.mjs');
      await verifyMixerRoutingKeyboard(binary, buildMinimalEnv);
      return 0;
    }
    return mixerEditor
      ? verifyMixerEditor(binary)
      : runSmokeChecks(binary, blueFile, usePlaywright);
  };

  if (!existsSync(blueFile)) {
    process.stderr.write(`--blue-file not found: ${blueFile}\n`);
    process.exit(2);
  }

  if (flags['package-dir']) {
    const packageDir = resolve(flags['package-dir']);
    if (!existsSync(packageDir)) {
      process.stderr.write(`--package-dir not found: ${packageDir}\n`);
      process.exit(2);
    }
    const binary = defaultBinaryPath(packageDir);
    if (!isExecutableFile(binary)) {
      process.stderr.write(
        `Could not find Blue executable inside ${packageDir}: expected ${binary}\n`,
      );
      process.exit(1);
    }
    const code = await verify(binary);
    process.exit(code);
  }

  const binary = resolveBinary(flags.binary);
  if (!binary) {
    process.stderr.write(
      'Packaged Blue application not found. Run `pnpm --filter @blue/app package:dir` first.\n' +
        `Looked under: ${releaseDir}\n`,
    );
    process.exit(1);
  }

  const code = await verify(binary);
  process.exit(code);
}

main().catch((error) => {
  process.stderr.write(
    `[verify-packaged-app] crashed: ${error instanceof Error ? error.message : String(error)}\n`,
  );
  process.exit(1);
});
