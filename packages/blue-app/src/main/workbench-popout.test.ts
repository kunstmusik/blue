import { EventEmitter } from 'node:events';
import { describe, expect, it, vi } from 'vite-plus/test';
import type { WebContents, WindowOpenHandlerResponse } from 'electron';
import { configureWorkbenchPopouts } from './workbench-popout';

function setup(entryUrl: string) {
  const contents = Object.assign(new EventEmitter(), { setWindowOpenHandler: vi.fn() });
  const register = vi.fn();
  configureWorkbenchPopouts(
    contents as unknown as WebContents,
    entryUrl,
    'preload.js',
    () => 1.25,
    register,
  );
  const decide = (url: string): WindowOpenHandlerResponse =>
    contents.setWindowOpenHandler.mock.calls[0]![0]({ url });
  return { contents, decide, register };
}

describe('workbench popouts', () => {
  it.each([
    ['file:///Blue%20App/renderer/index.html', 'file:///Blue%20App/renderer/popout.html'],
    ['http://localhost:5173/app/', 'http://localhost:5173/app/popout.html'],
  ])('only opens the exact sibling of %s', (entry, popout) => {
    const { decide } = setup(entry);
    expect(decide(popout + '?id=group#panel')).toMatchObject({
      action: 'allow',
      overrideBrowserWindowOptions: {
        webPreferences: {
          preload: 'preload.js',
          contextIsolation: true,
          nodeIntegration: false,
          zoomFactor: 1.25,
        },
      },
    });
    for (const url of [
      'about:blank',
      'https://example.org/popout.html',
      popout.replace('popout.html', 'other/popout.html'),
      entry + '?page=popout.html',
      'invalid URL',
    ]) {
      expect(decide(url)).toEqual({ action: 'deny' });
    }
  });

  it('registers a loaded local group and blocks subsequent navigation and redirects away', () => {
    const { contents, register } = setup('file:///app/index.html');
    const url = 'file:///app/popout.html?id=group%201';
    const child = {
      webContents: Object.assign(new EventEmitter(), {
        getURL: () => url,
        setWindowOpenHandler: vi.fn(),
      }),
    };
    contents.emit('did-create-window', child, { url });
    child.webContents.emit('did-finish-load');
    expect(register).toHaveBeenCalledWith(child, { popoutGroupId: 'group 1' });
    for (const eventName of ['will-navigate', 'will-redirect']) {
      const preventDefault = vi.fn();
      child.webContents.emit(eventName, { url, isMainFrame: true, preventDefault });
      expect(preventDefault).not.toHaveBeenCalled();
      child.webContents.emit(eventName, {
        url: 'https://example.org/',
        isMainFrame: true,
        preventDefault,
      });
      expect(preventDefault).toHaveBeenCalledOnce();
    }
  });
});
