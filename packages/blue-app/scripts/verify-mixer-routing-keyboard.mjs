// SPDX-License-Identifier: GPL-3.0-or-later
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { BlueData, Channel, GenericInstrument, GenericScore, TimeDuration } from '@blue/data';
import { _electron as electron } from 'playwright';

function createFixture(profile, projectAudioLifetime) {
  const realtimeRender = {
    projectAudioLifetime,
    audioDriverEnabled: true,
    audioDriver: 'null',
    audioOutText: 'dac',
  };
  writeFileSync(join(profile, 'program-settings.json'), JSON.stringify({ realtimeRender }));
  const data = new BlueData();
  for (const [id, name, destination] of [
    ['1', 'Lead', 'aTone, aTone'],
    ['2', 'Pad', '"Pinned", aTone, aTone'],
  ]) {
    const instrument = new GenericInstrument();
    instrument.setName(name);
    instrument.setText(`aTone oscili .1, p4\nblueMixerOut ${destination}`);
    data.getArrangement().addInstrumentWithId(instrument, id);
  }
  const mixer = data.getMixer();
  mixer.setEnabled(true);
  const pinned = new Channel();
  pinned.setName('Pinned');
  mixer.getSubChannels().push(pinned);
  const notes = new GenericScore();
  notes.setScoreText('i1 0 .4 330\ni2 0 .4 220');
  notes.setSubjectiveDuration(TimeDuration.beats(0.5));
  data.getScore()[0][0].push(notes);
  data.setRenderEndTime(0.5);
  data.setLoopRendering(true);
  const file = join(profile, 'mixer-routing.blue');
  writeFileSync(file, data.saveToString());
  return file;
}

async function press(locator, key) {
  await locator.focus();
  await locator.press(key);
}

async function expectFocused(locator) {
  await locator.and(locator.page().locator(':focus')).waitFor();
}

async function waitFor(read, accepts, reason) {
  const deadline = performance.now() + 10000;
  do {
    const state = await read();
    if (accepts(state)) return state;
    await delay(25);
  } while (performance.now() < deadline);
  assert.fail(reason);
}

async function tabTo(locator) {
  const page = locator.page();
  const focused = locator.and(page.locator(':focus'));
  for (let step = 0; step < 10; step++) {
    if (await focused.isVisible()) return;
    await page.keyboard.press('Tab');
  }
  throw Error('Tab did not reach ' + locator);
}

async function floatMixer(app, main) {
  await main
    .getByTestId('dockview-dv-default-tab')
    .getByText('Mixer', { exact: true })
    .click({ button: 'right' });
  const float = main.getByRole('menuitem', { name: 'Float', exact: true });
  await float.waitFor();
  assert(await float.isEnabled(), 'The Mixer cannot be floated');
  const [detached] = await Promise.all([
    app.waitForEvent('window', { timeout: 10000 }),
    float.click(),
  ]);
  const window = await app.browserWindow(detached);
  await window.evaluate((nativeWindow) => nativeWindow.focus());
  await detached.bringToFront();
  return detached;
}

async function runHistoryCommand(app, label) {
  // Playwright sends keys to Chromium. Invoke the native application menu
  // directly to exercise the same project-history command that it dispatches.
  await app.evaluate(({ Menu }, prefix) => {
    const find = (items) => {
      for (const item of items) {
        if (item.label?.startsWith(prefix)) return item;
        const nested = item.submenu && find(item.submenu.items);
        if (nested) return nested;
      }
    };
    const command = find(Menu.getApplicationMenu()?.items ?? []);
    if (!command?.enabled) throw Error('Unavailable history command ' + prefix);
    command.click();
  }, label);
}

async function checkRenameComposition(field, projectRevision) {
  const page = field.page();
  const input = await page.context().newCDPSession(page);
  const revision = await projectRevision();
  try {
    const candidate = '室';
    await input.send('Input.imeSetComposition', {
      text: candidate,
      selectionStart: candidate.length,
      selectionEnd: candidate.length,
      replacementStart: 0,
      replacementEnd: (await field.inputValue()).length,
    });
    assert.equal(await field.inputValue(), candidate);
    // A generic Playwright Enter may cancel the CDP composition before
    // Chromium dispatches the key. Exercise the renderer's composing key.
    await field.dispatchEvent('keydown', {
      key: 'Enter',
      isComposing: true,
      bubbles: true,
      cancelable: true,
    });
    await expectFocused(field);
    assert.equal(await projectRevision(), revision);
    await input.send('Input.imeSetComposition', { text: '', selectionStart: 0, selectionEnd: 0 });
  } finally {
    await input.detach();
  }
}

async function exerciseMixer(app, page) {
  const chain = (tap, name) => page.getByRole('listbox', { name: `${tap} chain for ${name}` });
  const rename = (name) => page.getByRole('button', { name: `Rename ${name}`, exact: true });
  const post = chain('Post', 'Lead');
  const pre = chain('Pre', 'Lead');
  const nextName = page.getByRole('textbox', { name: 'Subchannel name' });
  const projectRevision = async () => {
    const revision = await page.evaluate(
      async () => (await window.blueAPI.readProjectHistory()).revision,
    );
    assert(Number.isSafeInteger(revision), 'Project history revision unavailable');
    return revision;
  };
  const waitForProjectEdit = (revision) =>
    waitFor(projectRevision, (current) => current > revision, 'Project edit did not reach history');
  const beforeAdd = await projectRevision();
  await press(page.getByRole('button', { name: 'Add Subchannel', exact: true }), 'Enter');
  await waitForProjectEdit(beforeAdd);
  await press(rename('SubChannel2'), 'F2');
  await expectFocused(nextName);
  await checkRenameComposition(nextName, projectRevision);
  await nextName.fill('Cancelled');
  await page.keyboard.press('Escape');
  await expectFocused(rename('SubChannel2'));
  const beforeRename = await projectRevision();
  await page.keyboard.press('F2');
  await nextName.fill('Room');
  await page.keyboard.press('Enter');
  await expectFocused(rename('Room'));
  await waitForProjectEdit(beforeRename);

  const add = page.getByRole('dialog', { name: 'Add Send' });
  const roomChoice = add.getByRole('button', { name: 'Room', exact: true });
  const cancel = add.getByRole('button', { name: 'Cancel', exact: true });
  const savedRouteRevision = await projectRevision();
  await press(post, 'Alt+Enter');
  await expectFocused(cancel);
  await page.keyboard.press('Escape');
  await add.waitFor({ state: 'detached' });
  await expectFocused(post);
  assert.equal(await post.getByRole('option').count(), 0);
  assert.equal(await projectRevision(), savedRouteRevision);
  await page.keyboard.press('Alt+Enter');
  await expectFocused(cancel);
  await tabTo(roomChoice);
  await page.keyboard.press('Enter');
  await post.getByRole('option', { name: /Room/ }).waitFor();
  await waitForProjectEdit(savedRouteRevision);
  await expectFocused(post);
  const roomStrip = page.locator('[data-mixer-strip-id]').filter({ has: rename('Room') });
  await roomStrip.getByRole('button', { name: /Held peak readout -?\d+(\.\d+)? dBFS/ }).waitFor();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  const editor = page.getByRole('dialog', { name: 'Edit Send' });
  const amount = editor.getByRole('slider', { name: 'Send amount for Room' });
  await expectFocused(amount);
  const priorAmount = await amount.inputValue();
  const savedAmountRevision = await projectRevision();
  await page.keyboard.down('ArrowLeft');
  await page.keyboard.press('Escape');
  await page.keyboard.up('ArrowLeft');
  assert.equal(await amount.inputValue(), priorAmount);
  assert.equal(await projectRevision(), savedAmountRevision);
  await page.keyboard.press('Home');
  await amount.and(page.locator('[aria-valuetext="0.00"]')).waitFor();
  await waitForProjectEdit(savedAmountRevision);
  await page.keyboard.press('Escape');
  await editor.waitFor({ state: 'detached' });
  await expectFocused(post);

  const move = page.getByRole('dialog', { name: 'Move Send' });
  await page.keyboard.press('Alt+m');
  await move.waitFor();
  await page.keyboard.press('Escape');
  await move.waitFor({ state: 'detached' });
  await expectFocused(post);
  await page.keyboard.press('Alt+m');
  await move.waitFor();
  await tabTo(move.getByRole('button', { name: 'Lead Pre', exact: true }));
  const beforeMove = await projectRevision();
  await page.keyboard.press('Enter');
  await pre.getByRole('option', { name: /Room/ }).waitFor();
  await waitForProjectEdit(beforeMove);
  await expectFocused(pre);
  assert.equal(await post.getByRole('option').count(), 0);
  await runHistoryCommand(app, 'Undo');
  await post.getByRole('option', { name: /Room/ }).waitFor();
  await runHistoryCommand(app, 'Redo');
  await pre.getByRole('option', { name: /Room/ }).waitFor();

  const output = page.getByRole('combobox', { name: 'Output for Room', exact: true });
  await press(output, 'Enter');
  const pinned = page.getByRole('option', { name: 'Pinned', exact: true });
  await pinned.waitFor();
  await page.keyboard.press('p');
  await expectFocused(pinned);
  await page.keyboard.press('Enter');
  await output.filter({ hasText: 'Pinned' }).waitFor();
  const pinnedPre = chain('Pre', 'Pinned');
  await press(pinnedPre, 'Alt+Enter');
  const invalid = add.getByRole('button', { name: /Room.*(cycle|feedback)/i });
  await invalid.waitFor();
  assert(await invalid.isDisabled());
  await page.keyboard.press('Escape');
  await expectFocused(pinnedPre);
  assert.equal(await pinnedPre.getByRole('option').count(), 0);

  const pending = page
    .locator('.mixer-panel')
    .getByRole('status')
    .filter({ hasText: /writes directly/i });
  await press(rename('Pinned'), 'Delete');
  await pending.waitFor();
  await expectFocused(rename('Room'));
  await runHistoryCommand(app, 'Undo');
  await rename('Pinned').waitFor();
  await pending.waitFor({ state: 'hidden' });
}

async function verifyConfiguration(binary, lifetime, detached, buildMinimalEnv) {
  const profile = mkdtempSync(join(tmpdir(), 'blue-routing-keyboard-'));
  let app;
  let main;
  let page;
  try {
    const fixture = createFixture(profile, lifetime);
    const env = buildMinimalEnv({
      BLUE_VERIFY_USER_DATA_PATH: profile,
      BLUE_SHARED_PLAYBACK_TEST_PROFILE: '1',
    });
    // The packaged sidecar loads the stock CI runtime from LIBCSOUND_PATH.
    for (const name of [
      'LIBCSOUND_PATH',
      'CSOUND_LIBRARY_PATH',
      'OPCODE7DIR64',
      'LD_LIBRARY_PATH',
    ]) {
      if (process.env[name]) env[name] = process.env[name];
    }
    app = await electron.launch({
      executablePath: binary,
      args: ['--user-data-dir=' + profile],
      env,
    });
    main = await app.firstWindow();
    main.setDefaultTimeout(10000);
    await main.getByText('Project Properties', { exact: true }).first().waitFor();
    const settings = await main.evaluate(() => window.blueAPI.getProgramSettings());
    assert.equal(settings.realtimeRender.audioDriver, 'null');
    assert.equal(settings.realtimeRender.audioDriverEnabled, true);
    assert.equal(settings.realtimeRender.projectAudioLifetime, lifetime);
    assert(await main.evaluate((file) => window.blueAPI.openFilePath(file), fixture));
    await app.evaluate(({ BrowserWindow }) => {
      BrowserWindow.getAllWindows()
        .find((window) => !window.getParentWindow())
        .webContents.send('native-menu-command', {
          type: 'focus-panel',
          panelId: 'MixerTopComponent',
        });
    });
    page = main;
    await main.getByRole('button', { name: 'Add Subchannel', exact: true }).waitFor();
    const dockTool = main
      .locator('[data-aux-panel-id="MixerTopComponent"]')
      .getByRole('button', { name: 'Dock tool window', exact: true });
    if (await dockTool.isVisible()) await dockTool.click();
    if (detached) page = await floatMixer(app, main);
    page.setDefaultTimeout(8000);
    await page.getByRole('button', { name: 'Add Subchannel', exact: true }).waitFor();
    await main.evaluate(() => window.blueAPI.togglePlay());
    const before = await waitFor(
      () => main.evaluate(() => window.blueAPI.getSharedPlaybackStatus()),
      (status) => status.transport === 'playing' && status.fence?.runToken,
      'The fixture did not start shared playback',
    );
    assert.equal(before.effective, lifetime);
    await exerciseMixer(app, page);
    const after = await main.evaluate(() => window.blueAPI.getSharedPlaybackStatus());
    assert.equal(after.transport, 'playing');
    for (const key of ['documentId', 'sessionId', 'generation', 'runToken'])
      assert.equal(after.fence?.[key], before.fence[key], key);
    console.log(
      lifetime,
      detached ? 'detached Mixer' : 'main Mixer',
      'keyboard and status checks passed',
    );
  } catch (error) {
    if (main)
      console.error(
        'Shared playback',
        await main.evaluate(() => window.blueAPI.getSharedPlaybackStatus()).catch(String),
      );
    if (page)
      console.error(
        lifetime,
        detached ? 'detached Mixer' : 'main Mixer',
        await page
          .locator(':focus')
          .ariaSnapshot({ timeout: 1500 })
          .catch(() => 'No focused control'),
        await page
          .getByRole('dialog')
          .ariaSnapshot({ timeout: 1500 })
          .catch(() => 'No open dialog'),
        await page
          .getByRole('menu')
          .ariaSnapshot({ timeout: 1500 })
          .catch(() => 'No open menu'),
      );
    throw error;
  } finally {
    if (app) {
      await app.evaluate(({ app }) => app.exit(0)).catch(() => {});
      await app.close().catch(() => {});
    }
    rmSync(profile, { recursive: true, force: true, maxRetries: 3 });
  }
}

export async function verifyMixerRoutingKeyboard(binary, buildMinimalEnv) {
  for (const lifetime of ['renderOnPlay', 'alwaysOn']) {
    for (const detached of [false, true])
      await verifyConfiguration(binary, lifetime, detached, buildMinimalEnv);
  }
}
