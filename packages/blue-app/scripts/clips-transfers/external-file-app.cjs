const assert = require('node:assert/strict');
const path = require('node:path');
const { app, BrowserWindow, ipcMain } = require('electron');

const { BLUE_CLIPS_EXTERNAL_FILE: file, BLUE_CLIPS_EXTERNAL_ICON: icon } = process.env;
assert(file && path.isAbsolute(file), 'The drag fixture needs an absolute WAV path');
assert(icon && path.isAbsolute(icon), 'The drag fixture needs an absolute icon path');

app.whenReady().then(async () => {
  const source = new BrowserWindow({
    title: 'External file source',
    // The file source shares its half of the desktop with Blue's main window.
    // Keep it exposed when the separate Clips window takes foreground focus.
    alwaysOnTop: true,
    webPreferences: { preload: path.join(__dirname, 'external-file-preload.cjs') },
  });
  ipcMain.on('clips-fixture:start-file-drag', ({ sender, senderFrame }) => {
    if (sender === source.webContents && senderFrame === sender.mainFrame) {
      sender.startDrag({ file, icon });
    }
  });
  const page = `<!doctype html><meta charset="utf-8">
    <title>External file source</title>
    <body style="display:grid;place-items:center;min-height:100vh;margin:0">
      <button id="file" type="button" draggable="true">Drag WAV file</button>
    </body>`;
  await source.loadURL('data:text/html;charset=utf-8,' + encodeURIComponent(page));
});

app.on('window-all-closed', () => app.quit());
