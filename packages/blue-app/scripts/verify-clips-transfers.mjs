import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { _electron as electron } from 'playwright';
import { createProject, seedUserLibrary } from './clips-transfers/fixture.mjs';
import { arrangeWindows, nativeDrag, until } from './clips-transfers/native-drag.mjs';

const pkg = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const profile = mkdtempSync(path.join(os.tmpdir(), 'blue-clips-transfers-'));
const { file, audioFile } = createProject(profile);
const env = { ...process.env, BLUE_VERIFY_USER_DATA_PATH: profile };
delete env.ELECTRON_RUN_AS_NODE;
const app = await electron.launch({
  cwd: pkg,
  args: [pkg, '--user-data-dir=' + profile],
  env,
  timeout: 60000,
});
const main = await app.firstWindow();
let grid;
async function menuCommand(command) {
  // A just-docked popout can still appear in getAllWindows() during teardown.
  const shell = await app.browserWindow(main);
  try {
    await shell.evaluate((win, cmd) => win.webContents.send('native-menu-command', cmd), command);
  } finally {
    await shell.dispose();
  }
}
const openPanel = (id) => menuCommand({ type: 'focus-panel', panelId: id });
const history = () => main.evaluate(() => window.blueAPI.readProjectHistoryEntries());
const read = () => main.evaluate(() => window.blueAPI.getProjectDocument());
const cell = (scene, group, track) =>
  grid
    .locator('td [data-grid-focus]')
    .filter({ visible: true })
    .and(
      grid.getByRole('button', {
        name: new RegExp('^' + scene + ', ' + group + ' / ' + track + ','),
      }),
    );
const slot = (doc, scene, groupName, trackName) => {
  const group = doc.score.layerGroups.find((g) => g.name === groupName);
  const track = group.layers.find((t) => t.name === trackName);
  return doc.clips.scenes
    .find((s) => s.name === scene)
    .cells.find((c) => c.groupId === group.groupId && c.trackId === track.layerId);
};

async function edit(label, gesture, check) {
  const before = await history();
  await gesture();
  await until(label, read, check);
  const after = await history();
  assert.equal(after.revision, before.revision + 1, label + ' must commit exactly once');
  console.log('PASS', label);
}

async function menuItem(control, name) {
  await control.focus();
  await control.press('Shift+F10');
  await control.page().getByRole('menuitem', { name, exact: true }).press('Enter');
}

async function choose(dialog, field, label) {
  const trigger = dialog.getByRole('combobox', { name: field, exact: true });
  await trigger.press('Space');
  await dialog.page().getByRole('option', { name: label, exact: true }).press('Enter');
  await until(
    'the picker restores focus after choosing ' + label,
    () =>
      trigger.evaluate((el) => ({
        closed: el.getAttribute('aria-expanded') === 'false',
        focused: el.ownerDocument.activeElement === el,
        label: el.textContent.trim(),
      })),
    (state) => state.closed && state.focused && state.label === label,
  );
}

function sceneGrip(name) {
  return grid.getByTitle('Drag scene ' + name, { exact: true });
}

// The fixture snaps down to whole beats at 12.5 CSS pixels per beat. Point just
// inside bar five so rounding to a physical screen pixel stays inside beat 16.
const barFiveOffset = 16.25 * 12.5;

async function fileDrops() {
  await openPanel('BlueFileManagerTopComponent');
  const favorite = main.getByText('Acceptance recordings', { exact: true });
  await favorite.click();
  const wav = main
    .locator('[draggable="true"]')
    .filter({ has: main.locator('span[title]').filter({ hasText: 'phrase.wav' }) });
  await edit(
    'File Manager WAV to detached bin',
    () => nativeDrag(app, wav, cell('Chorus', 'Band', 'Drums')),
    (doc) => slot(doc, 'Chorus', 'Band', 'Drums')?.itemType.endsWith('AudioClip'),
  );
  const external = await electron.launch({
    args: [
      fileURLToPath(new URL('./clips-transfers/external-file-app.cjs', import.meta.url)),
      '--user-data-dir=' + path.join(profile, 'external-file-source'),
    ],
    env: {
      ...env,
      BLUE_CLIPS_EXTERNAL_FILE: audioFile,
      BLUE_CLIPS_EXTERNAL_ICON: path.join(pkg, 'assets', 'blueIcon_32x32.png'),
    },
    timeout: 60000,
  });
  try {
    const source = await external.firstWindow();
    await arrangeWindows(app, [source, grid], new Map([[source, external]]));
    await edit(
      'OS file drop to detached bin',
      async () => {
        await nativeDrag(
          app,
          source.getByRole('button', { name: 'Drag WAV file' }),
          cell('Bridge', 'Band', 'Drums'),
          { sourceApp: external },
        );
        const types = await grid.evaluate(
          () =>
            window.nativeTransferTrace.findLast((event) => event.type === 'drop' && event.trusted)
              ?.types,
        );
        assert(types?.includes('Files'), 'The native drop must carry an OS file');
        assert(
          !types.includes('application/x-blue-file-manager-file'),
          'The external source must use its OS file path',
        );
      },
      (doc) => slot(doc, 'Bridge', 'Band', 'Drums')?.itemType.endsWith('AudioClip'),
    );
  } finally {
    await external.close();
  }
}

async function libraryTransfers() {
  await openPanel('LibrariesTopComponent');
  const tree = main.getByRole('tree', { name: 'User SoundObjects', exact: true });
  await tree.getByRole('button', { name: 'Expand SoundObjects' }).click();
  const fromUser = tree
    .getByRole('treeitem')
    .filter({ has: main.getByRole('button', { name: 'Transfer motif', exact: true }) })
    .last();
  const to = cell('Chorus', 'Band', 'Bass');
  await edit(
    'User Library drop makes an independent One-shot',
    () => nativeDrag(app, fromUser, to),
    (doc) =>
      slot(doc, 'Chorus', 'Band', 'Bass')?.itemType.endsWith('GenericScore') &&
      slot(doc, 'Chorus', 'Band', 'Bass').mode === 'oneShot',
  );

  await openPanel('SoundObjectLibraryTopComponent');
  const projectTree = main.getByRole('tree', { name: 'Project SoundObjects', exact: true });
  const fromProject = projectTree.getByRole('treeitem').filter({ hasText: 'Transfer motif' });
  await edit(
    'Project SoundObjects drop links the selected definition',
    () => nativeDrag(app, fromProject, cell('Bridge', 'Band', 'Bass')),
    (doc) => slot(doc, 'Bridge', 'Band', 'Bass')?.itemType.endsWith('Instance'),
  );
  await projectTree.press('Shift+F10');
  await main.getByRole('menuitem', { name: 'Copy', exact: true }).press('Enter');
  const pasteTarget = cell('Chorus', 'Band', 'Hit');
  await pasteTarget.focus();
  await edit(
    'keyboard paste from Project SoundObjects creates a link',
    () => pasteTarget.press(process.platform === 'darwin' ? 'Meta+v' : 'Control+v'),
    (doc) => slot(doc, 'Chorus', 'Band', 'Hit')?.itemType.endsWith('Instance'),
  );
  await edit(
    'explicit independent paste makes an editable copy',
    () => menuItem(pasteTarget, 'Paste Independent Copy'),
    (doc) => slot(doc, 'Chorus', 'Band', 'Hit')?.itemType.endsWith('GenericScore'),
  );
}

async function moveAndCopy() {
  const src = cell('Verse', 'Band', 'Drums');
  const copy = cell('Chorus', 'Other', 'Bass');
  const dst = cell('Bridge', 'Other', 'Bass');
  let before = await history();
  await nativeDrag(app, src, copy, { cancel: true });
  assert.equal((await history()).revision, before.revision, 'Escape cancels the native transfer');
  await edit(
    'platform copy modifier preserves the source',
    () => nativeDrag(app, src, copy, { copy: true }),
    (doc) =>
      slot(doc, 'Verse', 'Band', 'Drums')?.clipId === 'original-0' &&
      slot(doc, 'Chorus', 'Other', 'Bass')?.name === 'Drum loop' &&
      slot(doc, 'Chorus', 'Other', 'Bass').clipId !== 'original-0',
  );
  const identity = slot(await read(), 'Chorus', 'Other', 'Bass').clipId;
  await edit(
    'plain drag moves the same clip',
    () => nativeDrag(app, copy, dst),
    (doc) =>
      !slot(doc, 'Chorus', 'Other', 'Bass') &&
      slot(doc, 'Bridge', 'Other', 'Bass')?.clipId === identity,
  );
  before = await history();
  await nativeDrag(app, dst, dst, { expectRejection: true });
  assert.equal((await history()).revision, before.revision, 'same-bin drag is a no-op');

  await menuItem(dst, 'Move to bin');
  const dialog = grid.getByRole('dialog', { name: 'Move to bin', exact: true });
  await choose(dialog, 'Scene', 'Chorus');
  await choose(dialog, 'Track', 'Other / Bass');
  await edit(
    'keyboard move returns the same clip to the selected Track',
    () => dialog.getByRole('button', { name: 'Move', exact: true }).press('Enter'),
    (doc) =>
      !slot(doc, 'Bridge', 'Other', 'Bass') &&
      slot(doc, 'Chorus', 'Other', 'Bass')?.clipId === identity,
  );
  await edit(
    'scene grip reorders the same row',
    () => nativeDrag(app, sceneGrip('Verse'), grid.locator('[data-scene-drop-end]')),
    (doc) =>
      doc.clips.scenes.at(-1).name === 'Verse' &&
      slot(doc, 'Verse', 'Band', 'Drums')?.clipId === 'original-0',
  );
  const sceneActions = grid.getByRole('button', { name: 'Verse, scene actions', exact: true });
  await edit(
    'keyboard reorder moves the same scene up one row',
    async () => {
      await sceneActions.press('Enter');
      await grid.getByRole('menuitem', { name: 'Move up', exact: true }).press('Enter');
    },
    (doc) => doc.clips.scenes[1].name === 'Verse',
  );
}

async function scoreTransfers() {
  await openPanel('ScoreTopComponent');
  // Click the Score background to dismiss any auto-hidden Library overlay.
  const row = main
    .locator('[data-track-layer-group]')
    .first()
    .locator('[data-timeline-layer-row]')
    .first();
  const modifier = process.platform === 'darwin' ? 'Meta' : 'Control';
  for (const [name, track, type] of [
    ['Score instance', 'Bass', 'Instance'],
    ['Score audio', 'Drums', 'AudioClip'],
  ]) {
    const item = main.getByRole('button', { name: name + ', Track item actions', exact: true });
    const placed = (doc, scene) => {
      const bin = slot(doc, scene, 'Band', track);
      return (
        bin?.name === name &&
        bin.itemType === type &&
        bin.durationBeats === 4 &&
        bin.mode === 'oneShot'
      );
    };
    await item.click();
    assert.equal(
      await main.getByRole('button', { name: 'Transfer selected item to Clips' }).count(),
      0,
    );
    await item.press(modifier + '+c');
    await edit(
      'Score clipboard pastes ' + name + ' into a bin',
      () => cell('Chorus', 'Band', track).press(modifier + '+v'),
      (doc) => placed(doc, 'Chorus'),
    );
    await menuItem(item, 'Copy to Clips…');
    const dialog = main.getByRole('dialog', { name: 'Copy to Clips', exact: true });
    await choose(dialog, 'Scene', 'Bridge');
    assert(await dialog.getByRole('combobox', { name: 'Track' }).isDisabled());
    await edit(
      'Copy to Clips places ' + name + ' on its owning Track',
      () => dialog.getByRole('button', { name: 'Copy', exact: true }).press('Enter'),
      (doc) => placed(doc, 'Bridge'),
    );
  }
  const src = cell('Verse', 'Band', 'Drums');
  const before = await history();
  await nativeDrag(app, src, row, { offset: barFiveOffset });
  const preview = main.getByRole('dialog', { name: 'Place Clip in Score', exact: true });
  await preview.waitFor();
  assert.equal(Number(await preview.getByLabel('Insertion beat').inputValue()), 16);
  await preview.getByRole('button', { name: 'Cancel' }).press('Enter');
  assert.equal((await history()).revision, before.revision);
  await nativeDrag(app, sceneGrip('Verse'), row, { offset: barFiveOffset });
  const proposal = main.getByRole('dialog', { name: 'Place Scene in Score', exact: true });
  await proposal.waitFor();
  assert.equal(Number(await proposal.getByLabel('Insertion beat').inputValue()), 16);
  const count = (doc) =>
    doc.score.layerGroups.flatMap((g) => g.layers).flatMap((t) => t.items).length;
  const old = count(await read());
  await edit(
    'scene places all six Score items at bar five',
    () =>
      proposal
        .getByRole('button', { name: 'Place in Score', exact: true, disabled: false })
        .press('Enter'),
    (doc) => count(doc) === old + 6,
  );
  const placements = (doc) =>
    doc.score.layerGroups.flatMap((g) =>
      g.layers.flatMap((t) =>
        t.items
          .filter((item) => item.startBeats >= 16)
          .map((item) => [g.name, t.name, item.name, item.startBeats, item.durationBeats]),
      ),
    );
  const pointerItems = placements(await read());
  assert.deepEqual(
    pointerItems.map((entry) => [entry[1], entry[3], entry[4]]),
    [
      ['Drums', 16, 4],
      ['Drums', 20, 4],
      ['Drums', 24, 4],
      ['Drums', 28, 4],
      ['Bass', 16, 16],
      ['Hit', 16, 1],
    ],
  );
  await edit(
    'one Undo removes all six items',
    () => menuCommand({ type: 'undo' }),
    (doc) => count(doc) === old,
  );
  const actions = grid.getByRole('button', { name: 'Verse, scene actions', exact: true });
  await actions.press('Enter');
  await grid.getByRole('menuitem', { name: 'Place in Score', exact: true }).press('Enter');
  const keyboard = grid.getByRole('dialog', { name: 'Place Scene in Score' });
  const beat = keyboard.getByLabel('Insertion beat');
  assert.equal(Number(await beat.inputValue()), 0);
  await beat.fill('16');
  await beat.press('Tab');
  await keyboard.getByRole('button', { name: 'Refresh Preview' }).press('Enter');
  await edit(
    'keyboard and pointer place the same six items',
    () =>
      keyboard
        .getByRole('button', { name: 'Place in Score', exact: true, disabled: false })
        .press('Enter'),
    (doc) => count(doc) === old + 6,
  );
  assert.deepEqual(placements(await read()), pointerItems);
}

async function interruptedTransfers() {
  const destination = cell('Bridge', 'Band', 'Hit');
  const from = cell('Verse', 'Band', 'Hit');
  const before = await history();
  await nativeDrag(app, from, destination, {
    expectRejection: true,
    onHover: async () => {
      await grid
        .getByRole('status')
        .filter({ hasText: 'Move clip to Bridge / Band / Hit' })
        .waitFor();
      await main.evaluate(async () => {
        const { documentId, sessionId, score, clips } = await window.blueAPI.getProjectDocument();
        const { revision } = await window.blueAPI.readProjectHistoryEntries();
        const group = score.layerGroups.find((g) => g.name === 'Band');
        const contextId = crypto.randomUUID();
        const participant = await window.blueAPI.registerHistoryParticipant({
          contextId,
          documentId,
          acceptedRevision: revision,
        });
        if (!participant.ok) throw new Error(participant.reason);
        const result = await window.blueAPI.commitProjectHistory({
          documentId,
          expectedRevision: revision,
          operationId: crypto.randomUUID(),
          contextSequence: 1,
          origin: { contextId, viewId: 'ClipsTopComponent' },
          label: 'Set Stop',
          patches: [
            {
              clips: {
                type: 'setStop',
                sceneId: clips.scenes.find((s) => s.name === 'Bridge').id,
                track: {
                  rootGroupId: group.groupId,
                  trackId: group.layers.find((t) => t.name === 'Hit').layerId,
                  projectSessionId: sessionId,
                  projectRevision: revision,
                },
                expected: { kind: 'keep' },
              },
            },
          ],
        });
        await window.blueAPI.unregisterHistoryParticipant({ contextId });
        if (result.status !== 'committed') throw new Error(JSON.stringify(result));
      });
      await until(
        'the detached window observes the Stop',
        () => destination.getAttribute('aria-label'),
        (label) => label?.endsWith('Stop'),
      );
    },
  });
  assert.equal((await history()).revision, before.revision + 1);
  assert.equal(slot(await read(), 'Bridge', 'Band', 'Hit')?.kind, 'stop');
  assert.equal(slot(await read(), 'Verse', 'Band', 'Hit')?.clipId, 'original-2');
  console.log('PASS a replacement during drag preserves the new occupant');

  await openPanel('ScoreTopComponent');
  const row = main.locator('[data-timeline-layer-row]').first();
  const closeRevision = (await history()).revision;
  const feedback = main.getByRole('status').filter({ hasText: 'Place scene at beat 16' });
  await nativeDrag(app, sceneGrip('Verse'), row, {
    offset: barFiveOffset,
    expectRejection: true,
    onHover: async () => {
      await feedback.waitFor();
      const closed = grid.waitForEvent('close');
      const win = await app.browserWindow(grid);
      await win.evaluate((w) => w.close());
      await closed;
      await win.dispose();
    },
  });
  assert.equal((await history()).revision, closeRevision);
  assert.equal(await main.getByRole('dialog', { name: 'Place Scene in Score' }).count(), 0);
  await feedback.waitFor({ state: 'hidden' });
  console.log('PASS closing the source window cancels a cross-window drag');
}

async function floatPanel(page, title) {
  await page.getByText(title, { exact: true }).first().click({ button: 'right' });
  const detached = app.waitForEvent('window');
  await page.getByRole('menuitem', { name: 'Float', exact: true }).click();
  return detached;
}

async function dockPanel(page, title) {
  await page.getByText(title, { exact: true }).first().click({ button: 'right' });
  const closed = page.waitForEvent('close');
  await page.getByRole('menuitem', { name: 'Dock', exact: true }).click();
  await closed;
}

async function detachedLibrary() {
  await openPanel('SoundObjectLibraryTopComponent');
  const library = await floatPanel(main, 'Project SoundObjects');
  const tree = library.getByRole('tree', { name: 'Project SoundObjects' });
  await tree.waitFor();
  await arrangeWindows(app, [main, library]);
  const motif = tree.getByRole('treeitem').filter({ hasText: 'Transfer motif' });
  await edit(
    'detached project definition links into a docked bin',
    () => nativeDrag(app, motif, cell('Bridge', 'Band', 'Drums')),
    (doc) => slot(doc, 'Bridge', 'Band', 'Drums')?.itemType.endsWith('Instance'),
  );
  await tree.focus();
  await tree.press('Shift+F10');
  await library.getByRole('menuitem', { name: 'Copy', exact: true }).press('Enter');
  const paste = cell('Chorus', 'Other', 'Bass');
  await edit(
    'keyboard copy from a detached Library pastes into a docked bin',
    () => paste.press(process.platform === 'darwin' ? 'Meta+v' : 'Control+v'),
    (doc) => slot(doc, 'Chorus', 'Other', 'Bass')?.itemType.endsWith('Instance'),
  );
  await dockPanel(library, 'Project SoundObjects');
}

async function detachedScore() {
  await openPanel('ScoreTopComponent');
  const score = await floatPanel(main, 'Score');
  await openPanel('ClipsTopComponent');
  await arrangeWindows(app, [main, score]);
  const item = score.getByRole('button', { name: 'Score instance, Track item actions' });
  const modifier = process.platform === 'darwin' ? 'Meta' : 'Control';
  await item.click();
  await item.press(modifier + '+c');
  await edit(
    'detached Score clipboard pastes on a different Track in docked Clips',
    () => cell('Bridge', 'Other', 'Bass').press(modifier + '+v'),
    (doc) => slot(doc, 'Bridge', 'Other', 'Bass')?.name === 'Score instance',
  );
  await menuItem(item, 'Copy to Clips…');
  const dialog = score.getByRole('dialog', { name: 'Copy to Clips', exact: true });
  await choose(dialog, 'Scene', 'Bridge');
  assert(await dialog.getByRole('combobox', { name: 'Track' }).isDisabled());
  await edit(
    'detached Score menu copies to the owning Track with the same name',
    () => dialog.getByRole('button', { name: 'Copy', exact: true }).press('Enter'),
    (doc) => slot(doc, 'Bridge', 'Band', 'Bass')?.name === 'Score instance',
  );
  await dockPanel(score, 'Score');
}

try {
  main.setDefaultTimeout(8000);
  await main.getByText('Project Properties', { exact: true }).first().waitFor({ timeout: 30000 });
  assert(await main.evaluate((file) => window.blueAPI.openFilePath(file), file));
  await seedUserLibrary(main);
  await openPanel('ClipsTopComponent');
  await main.getByRole('grid', { name: 'Clips' }).waitFor();
  grid = main;
  const scenarios = {
    files: fileDrops,
    libraries: libraryTransfers,
    grid: moveAndCopy,
    score: scoreTransfers,
    interrupted: interruptedTransfers,
  };
  const requested = process.argv.slice(2);
  if (!requested.length || requested.includes('reverse')) await detachedLibrary();
  if (!requested.length || requested.includes('detached-score')) await detachedScore();
  const cases = requested.length
    ? requested.filter((name) => name !== 'reverse' && name !== 'detached-score')
    : Object.keys(scenarios);
  // Exercise main-window dispatch immediately after docking, even in a focused run.
  await openPanel('ClipsTopComponent');
  await main.getByRole('grid', { name: 'Clips' }).waitFor();
  if (cases.length) {
    grid = await floatPanel(main, 'Clips');
    grid.setDefaultTimeout(8000);
    await grid.getByRole('grid', { name: 'Clips' }).waitFor();
    await arrangeWindows(app, [main, grid]);
    for (const name of cases) {
      assert(Object.hasOwn(scenarios, name), 'unknown acceptance scenario ' + name);
      await scenarios[name]();
    }
  }
  const status = await main.evaluate(() => window.blueAPI.getClipPlaybackStatus());
  assert.equal(status.performanceId, null, 'authoring gestures cannot launch the transport');
  console.log(
    'Verified native Clips transfers on',
    process.platform,
    os.release(),
    process.env.GITHUB_SHA ?? '',
  );
} catch (error) {
  for (const page of app.windows()) {
    console.error(
      JSON.stringify(
        await page
          .evaluate(() => ({
            url: location.href,
            text: document.body.innerText.slice(-500),
            aim: window.nativeTransferAim,
            pointer: Object.fromEntries(
              Object.entries(window.nativeTransferPointer ?? {}).map(([type, at]) => [
                type,
                at && [at.x, at.y, at.name, at.types],
              ]),
            ),
            trace: window.nativeTransferTrace?.slice(-6),
            status: [...document.querySelectorAll('[role="status"], [role="alert"]')]
              .map((e) => e.textContent)
              .filter(Boolean),
          }))
          .catch((error) => ({ window: page.url(), error: String(error) })),
      ),
    );
  }
  throw error;
} finally {
  const closed = app.waitForEvent('close');
  await app.evaluate(({ app }) => app.exit(0)).catch(() => {});
  await closed;
  rmSync(profile, { recursive: true, force: true, maxRetries: 3 });
}
