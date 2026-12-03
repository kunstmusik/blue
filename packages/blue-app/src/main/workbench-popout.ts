import type { BrowserWindow, WebContents } from 'electron';

/** The workbench owns its Dockview children for their entire native window lifetime. */
export function configureWorkbenchPopouts(
  opener: WebContents,
  entryUrl: string,
  preload: string,
  zoomFactor: () => number,
  register: (window: BrowserWindow, options: { popoutGroupId?: string }) => void,
): void {
  const popoutUrl = new URL('popout.html', entryUrl).href;
  function parsePopout(url: string): URL | null {
    if (!URL.canParse(url)) return null;
    const parsed = new URL(url);
    return parsed.href.split(/[?#]/, 1)[0] === popoutUrl ? parsed : null;
  }

  opener.setWindowOpenHandler(({ url }) =>
    parsePopout(url)
      ? {
          action: 'allow',
          overrideBrowserWindowOptions: {
            backgroundColor: '#1a1a2e',
            webPreferences: {
              preload,
              contextIsolation: true,
              nodeIntegration: false,
              zoomFactor: zoomFactor(),
            },
            show: true,
            title: 'Blue',
          },
        }
      : { action: 'deny' },
  );
  opener.on('did-create-window', (child) => {
    const contents = child.webContents;
    contents.setWindowOpenHandler(() => ({ action: 'deny' }));
    const guard = (event: { url: string; isMainFrame: boolean; preventDefault(): void }) => {
      if (event.isMainFrame && !parsePopout(event.url)) event.preventDefault();
    };
    contents.on('will-navigate', guard);
    contents.on('will-redirect', guard);
    contents.once('did-finish-load', () => {
      const url = parsePopout(contents.getURL());
      if (url) register(child, { popoutGroupId: url.searchParams.get('id') ?? undefined });
    });
  });
}
