// SPDX-License-Identifier: GPL-3.0-or-later
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { BlueData, GenericInstrument, GenericScore, TimeBehavior, TimeDuration } from '@blue/data';
import { _electron as electron } from 'playwright';

const pkg = fileURLToPath(new URL('../', import.meta.url));
const binary = process.env.BLUE_ELECTRON_BINARY;
const original = 'aTone = vco2(p5, p4)\nblueMixerOut(aTone, aTone)';
const invalid = 'aTone = missingIdentifier\nblueMixerOut(aTone, aTone)';
const filtered =
  'aTone = vco2(p5, p4)\naTone = zdf_ladder(aTone, 800, .5)\nblueMixerOut(aTone, aTone)';

function createFixture(profile, lifetime) {
  const realtimeRender = {
    projectAudioLifetime: lifetime,
    audioDriverEnabled: true,
    audioDriver: 'null',
    audioOutText: 'dac',
  };
  writeFileSync(join(profile, 'program-settings.json'), JSON.stringify({ realtimeRender }));
  const data = new BlueData();
  const instrument = new GenericInstrument();
  instrument.setText(original);
  data.getArrangement().addInstrumentWithId(instrument, '1');
  const notes = new GenericScore();
  notes.setScoreText('i1 0 0.12 330 0.1');
  notes.setTimeBehavior(TimeBehavior.NONE);
  notes.setSubjectiveDuration(TimeDuration.beats(0.5));
  data.getScore()[0][0].push(notes);
  data.setRenderStartTime(0);
  data.setRenderEndTime(0.5);
  data.setLoopRendering(true);
  const file = join(profile, 'orchestra.blue');
  writeFileSync(file, data.saveToString());
  return file;
}

async function waitForOwner(page, state) {
  const deadline = Date.now() + 10000;
  let owner;
  do {
    const snapshot = await page.evaluate(() => window.blueAPI.getLiveOrchestraStatus());
    owner = snapshot?.owners.find((entry) => entry.publicId === '1');
    if (owner?.state === state) return owner;
    await delay(50);
  } while (Date.now() < deadline);
  assert.fail('Expected ' + state + ', received ' + JSON.stringify(owner));
}

async function replaceBody(page, text) {
  const editor = page.locator('.cm-content:visible').first();
  await editor.click();
  await editor.press('ControlOrMeta+a');
  await page.keyboard.insertText(text);
  return editor;
}

async function history(app, label) {
  await app.evaluate(({ Menu }, label) => {
    const find = (items) => {
      for (const item of items) {
        if (item.label?.startsWith(label)) return item;
        const nested = item.submenu && find(item.submenu.items);
        if (nested) return nested;
      }
    };
    const action = find(Menu.getApplicationMenu()?.items ?? []);
    if (!action?.enabled) throw Error('Unavailable history command ' + label);
    action.click();
  }, label);
}

async function expectLoop(status, fence) {
  const deadline = Date.now() + 10000;
  let priorBeat;
  do {
    const current = await status();
    assert.equal(current.transport, 'playing');
    assert.equal(current.fence.generation, fence.generation);
    assert.equal(current.fence.runToken, fence.runToken);
    if (current.positionBeat < priorBeat) return;
    priorBeat = current.positionBeat;
    await delay(50);
  } while (Date.now() < deadline);
  assert.fail('The Score playhead never wrapped on the original run');
}

async function run(lifetime) {
  const profile = mkdtempSync(join(tmpdir(), 'blue-orchestra-'));
  let app;
  let main;
  let detached;
  try {
    const file = createFixture(profile, lifetime);
    const env = {
      ...process.env,
      BLUE_VERIFY_USER_DATA_PATH: profile,
      BLUE_SHARED_PLAYBACK_TEST_PROFILE: '1',
    };
    delete env.ELECTRON_RUN_AS_NODE;
    delete env.BLUE_ENGINE_PATH;
    delete env.BLUE_VERIFY_MODE;
    delete env.BLUE_SHARED_PLAYBACK_CAPTURE_PATH;
    app = await electron.launch({
      cwd: pkg,
      executablePath: binary ? resolve(binary) : undefined,
      args: [...(binary ? [] : [pkg]), '--user-data-dir=' + profile],
      env,
      timeout: 60000,
    });
    main = await app.firstWindow();
    main.on('pageerror', (e) => console.error(e.message));
    main.setDefaultTimeout(10000);
    await main.getByText('Project Properties', { exact: true }).first().waitFor({ timeout: 30000 });
    const { realtimeRender } = await main.evaluate(() => window.blueAPI.getProgramSettings());
    assert.equal(realtimeRender.audioDriver, 'null');
    assert.equal(realtimeRender.audioDriverEnabled, true);
    assert.equal(realtimeRender.projectAudioLifetime, lifetime);
    assert(await main.evaluate((file) => window.blueAPI.openFilePath(file), file));
    await app.evaluate(({ BrowserWindow }) => {
      const shell = BrowserWindow.getAllWindows().find((w) => !w.getParentWindow());
      shell.webContents.send('native-menu-command', {
        type: 'focus-panel',
        panelId: 'OrchestraTopComponent',
      });
    });
    const apply = main.getByRole('button', { name: 'Apply to Audio', exact: true });
    await apply.waitFor();
    await main.evaluate(() => window.blueAPI.togglePlay());
    const before = await waitForOwner(main, 'current');
    const status = () => main.evaluate(() => window.blueAPI.getSharedPlaybackStatus());
    const initial = await status();
    assert.equal(initial.effective, lifetime);
    assert.equal(initial.transport, 'playing');
    assert(initial.fence?.runToken && before.accepted);
    await replaceBody(main, invalid);
    const draft = await waitForOwner(main, 'edited');
    assert.deepEqual(draft.accepted, before.accepted);
    await apply.click();
    const failed = await waitForOwner(main, 'failed');
    assert.deepEqual(failed.accepted, before.accepted);
    await main.getByRole('button', { name: 'Show Output', exact: true }).waitFor();

    await expectLoop(status, initial.fence);
    await main.getByText('Orchestra', { exact: true }).first().click({ button: 'right' });
    const floating = app.waitForEvent('window', { timeout: 10000 });
    await main.getByRole('menuitem', { name: 'Float', exact: true }).click();
    detached = await floating;
    detached.on('pageerror', (error) => console.error(error.message));
    detached.setDefaultTimeout(10000);
    const win = await app.browserWindow(detached);
    await win.evaluate((w) => w.focus());
    await detached.bringToFront();
    await detached.locator('[aria-label="Apply to Audio"][aria-disabled="false"]').waitFor();
    const editor = await replaceBody(detached, filtered);
    const correction = await waitForOwner(main, 'edited');
    assert.equal(
      correction.authoredDigest,
      createHash('sha256').update(filtered).digest('hex'),
      await editor.innerText(),
    );
    await editor.press('ControlOrMeta+Shift+Enter');
    const after = await waitForOwner(main, 'current');
    assert.notEqual(after.accepted?.version, before.accepted.version);
    assert.equal(after.accepted?.version, after.authored.version);
    const disable = detached.getByLabel('Disable assignment', { exact: true });
    const enable = detached.getByLabel('Enable assignment', { exact: true });
    // Engine status and the detached project projection arrive independently.
    // Observe both sides of each history transition before issuing the next.
    await disable.click();
    await Promise.all([waitForOwner(main, 'inactive'), enable.waitFor()]);
    await history(app, 'Undo');
    await Promise.all([waitForOwner(main, 'current'), disable.waitFor()]);
    await history(app, 'Redo');
    await Promise.all([waitForOwner(main, 'inactive'), enable.waitFor()]);
    await enable.click();
    await Promise.all([waitForOwner(main, 'current'), disable.waitFor()]);
    await expectLoop(status, initial.fence);
    console.log(
      lifetime,
      'passed draft, failed Apply, detached shortcut recovery, disable/enable and Undo/Redo across loop wraps',
    );
  } catch (error) {
    if (detached)
      console.error(
        'Detached Orchestra',
        await detached
          .evaluate(async () => ({
            historyRevision: (await window.blueAPI.readProjectHistory()).revision,
            assignments: Array.from(document.querySelectorAll('input[type="checkbox"]'), (el) => [
              el.getAttribute('aria-label'),
              el.checked,
            ]),
            text: document.body.innerText.slice(0, 400),
          }))
          .catch(String),
      );
    if (main)
      console.error(
        lifetime,
        await main
          .evaluate(async () => ({
            playback: await window.blueAPI.getSharedPlaybackStatus(),
            orchestra: await window.blueAPI.getLiveOrchestraStatus(),
            text: document.body.innerText.slice(0, 850),
          }))
          .catch(String),
      );
    throw error;
  } finally {
    if (app && app.process().exitCode === null) {
      const closed = app.waitForEvent('close', { timeout: 10000 });
      await app.evaluate(({ app }) => app.exit(0)).catch(() => {});
      await closed;
    }
    rmSync(profile, { recursive: true, force: true, maxRetries: 3 });
  }
}

for (const lifetime of ['renderOnPlay', 'alwaysOn']) await run(lifetime);
