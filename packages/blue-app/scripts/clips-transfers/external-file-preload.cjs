const { ipcRenderer } = require('electron');

window.addEventListener('dragstart', (event) => {
  if (!event.isTrusted || event.target.id !== 'file') return;
  event.preventDefault();
  ipcRenderer.send('clips-fixture:start-file-drag');
});
