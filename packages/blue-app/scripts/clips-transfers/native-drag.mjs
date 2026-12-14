import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import path from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';

const driver = fileURLToPath(new URL('./ClipDrag.java', import.meta.url));
const java = process.env.JAVA_HOME
  ? path.join(process.env.JAVA_HOME, 'bin', process.platform === 'win32' ? 'java.exe' : 'java')
  : 'java';
const driverArgs = [
  ...(process.platform === 'darwin' ? ['-Dapple.awt.UIElement=true'] : []),
  driver,
];
const viewports = new WeakMap();

export async function until(description, read, test) {
  const deadline = Date.now() + 12000;
  let value;
  do {
    value = await read();
    if (test(value)) return value;
    await delay(60);
  } while (Date.now() < deadline);
  const detail = value?.clips?.scenes ?? value;
  throw new Error(description + ': ' + JSON.stringify(detail).slice(0, 4500));
}

export async function arrangeWindows(app, pages, owners = new Map()) {
  const area = await app.evaluate(({ screen }) => screen.getPrimaryDisplay().workArea);
  const half = Math.floor(area.width / 2);
  for (const [i, page] of pages.entries()) {
    const win = await (owners.get(page) ?? app).browserWindow(page);
    await win.evaluate(
      (win, { area, half, i }) => {
        win.unmaximize();
        win.setMinimumSize(340, 360);
        win.setMenuBarVisibility(false);
        win.setBounds({ x: area.x + i * half, y: area.y, width: half, height: area.height });
        // Keep all four fixture tracks visible when a hosted desktop is only 1024px wide.
        win.webContents.setZoomFactor(Math.min(0.8, half / 930));
        win.show();
      },
      { area, half, i },
    );
    await win.evaluate((w) => w.focus());
    await page.bringToFront();
    viewports.set(
      page,
      await win.evaluate((w) => ({
        ...w.getContentBounds(),
        zoom: w.webContents.getZoomFactor(),
      })),
    );
    await win.dispose();
    await page.evaluate(() => {
      if (window.nativeTransferTrace) return;
      window.nativeTransferTrace = [];
      window.nativeTransferPointer = {};
      for (const type of ['mousemove', 'dragover']) {
        document.addEventListener(
          type,
          (e) => {
            if (e.isTrusted)
              window.nativeTransferPointer[type] = {
                x: e.clientX,
                y: e.clientY,
                element: e.target,
                name:
                  e.target.closest('[aria-label]')?.getAttribute('aria-label') ??
                  e.target.textContent?.slice(0, 65),
                types: Array.from(e.dataTransfer?.types ?? []),
              };
          },
          true,
        );
      }
      for (const type of ['mousedown', 'mouseup', 'dragstart', 'drop', 'dragend']) {
        document.addEventListener(
          type,
          (event) =>
            window.nativeTransferTrace.push({
              type,
              trusted: event.isTrusted,
              types: Array.from(event.dataTransfer?.types ?? []),
              point: [event.screenX, event.screenY, event.clientX, event.clientY],
              alt: event.altKey,
              ctrl: event.ctrlKey,
              target: event.target.closest('[aria-label]')?.getAttribute('aria-label'),
            }),
          true,
        );
      }
    });
  }
}

async function screenPoint(locator, offset) {
  await locator.waitFor({ state: 'visible' });
  // Wide Score rows can extend well beyond the viewport. Scroll the actual
  // insertion point into view horizontally without changing the requested beat.
  const pos = await locator.evaluate((el, offset) => {
    if (offset !== undefined) {
      const frame = el.getBoundingClientRect();
      for (let p = el.parentElement; p; p = p.parentElement) {
        if (
          p.clientWidth < p.scrollWidth &&
          ['auto', 'scroll'].includes(getComputedStyle(p).overflowX)
        ) {
          const bounds = p.getBoundingClientRect();
          p.scrollLeft += frame.left + offset - (bounds.left + p.clientWidth / 2);
          break;
        }
      }
    } else {
      el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }
    const b = el.getBoundingClientRect();
    const x =
      offset === undefined
        ? (Math.max(0, b.left) + Math.min(innerWidth, b.right)) / 2
        : b.left + offset;
    const y = (Math.max(0, b.top) + Math.min(innerHeight, b.bottom)) / 2;
    const hit = document.elementFromPoint(x, y);
    if (!el.contains(hit))
      throw new Error(
        'Covered transfer target: ' +
          el.outerHTML.slice(0, 180) +
          ' hit ' +
          hit?.outerHTML.slice(0, 180),
      );
    return { x, y };
  }, offset);
  const viewport = viewports.get(locator.page());
  return {
    x: Math.round(viewport.x + pos.x * viewport.zoom),
    y: Math.round(viewport.y + pos.y * viewport.zoom),
    client: pos,
  };
}

export async function nativeDrag(app, source, target, options = {}) {
  const page = target.page();
  const end = await screenPoint(target, options.offset);
  const start = await screenPoint(source);
  await page.evaluate(
    (aim) => {
      window.nativeTransferAim = aim;
      window.nativeTransferPointer.dragover = null;
    },
    { start, end },
  );
  const before = await page.evaluate(
    () => window.nativeTransferTrace.filter((e) => e.type === 'drop').length,
  );
  const child = spawn(
    java,
    [
      ...driverArgs,
      String(start.x),
      String(start.y),
      String(end.x),
      String(end.y),
      options.copy ? 'copy' : 'move',
    ],
    { stdio: ['pipe', 'pipe', 'inherit'] },
  );
  const exited = once(child, 'close');
  const output = createInterface({ input: child.stdout });
  let timer;
  const nextSignal = () =>
    Promise.race([
      once(output, 'line').then(([line]) => line),
      exited.then(([status]) => {
        throw new Error('Native input closed early, status ' + status);
      }),
      new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error('Native input did not reach the target')), 15000);
      }),
    ]).finally(() => clearTimeout(timer));
  try {
    assert.equal(await nextSignal(), 'ready');
    const sourceApp = options.sourceApp ?? app;
    async function focusSource() {
      const win = await sourceApp.browserWindow(source.page());
      try {
        async function activate() {
          await sourceApp.evaluate(({ app }) => app.focus({ steal: true }));
          await win.evaluate((w) => w.focus());
          await source.page().bringToFront();
        }
        if (process.platform === 'darwin') {
          // AppKit can finish deactivating the external WAV source after
          // Electron requests focus. Reacquire the key window before input.
          await until(
            'native source focus',
            async () => {
              await activate();
              await delay(80);
              return win.evaluate((w) => w.isFocused());
            },
            Boolean,
          );
        } else {
          await activate();
        }
      } finally {
        await win.dispose();
      }
    }
    await focusSource();
    await source.page().evaluate(() => {
      window.nativeTransferPointer.mousemove = null;
    });
    child.stdin.write('s\n');
    async function reach(phase, locator, eventType, point, offset) {
      let x = point.x,
        y = point.y;
      for (let attempt = 0; attempt < 3; attempt++) {
        assert.equal(await nextSignal(), phase);
        const host = locator.page();
        // macOS may consume the initial mouse move when the external
        // drag source closes. Re-aim before mouseDown, never replay a drag.
        if (phase === 'source' && process.platform === 'darwin') {
          for (let retry = 0; retry < 2; retry++) {
            if (await host.evaluate(() => Boolean(window.nativeTransferPointer.mousemove))) break;
            await focusSource();
            child.stdin.write('s\n');
            assert.equal(await nextSignal(), 'source');
          }
        }
        const observed = await until(
          'native ' + eventType + ' in the ' + phase + ' window',
          () =>
            locator.evaluate(
              (el, { eventType, offset }) => {
                const at = window.nativeTransferPointer[eventType];
                if (!at) return null;
                const rect = el.getBoundingClientRect();
                const wantedX =
                  offset === undefined
                    ? (Math.max(0, rect.left) + Math.min(innerWidth, rect.right)) / 2
                    : rect.left + offset;
                const wantedY = (Math.max(0, rect.top) + Math.min(innerHeight, rect.bottom)) / 2;
                return {
                  hit: el.contains(at.element),
                  name: at.name,
                  types: at.types,
                  dx: wantedX - at.x,
                  dy: wantedY - at.y,
                  wantedX,
                  wantedY,
                };
              },
              { eventType, offset },
            ),
          Boolean,
        );
        // On Windows and X11 Chrome can report different origins for ordinary
        // motion and native drag motion. Aim each phase using its own OS event.
        const { zoom } = viewports.get(host);
        const dx = Math.round(observed.dx * zoom);
        const dy = Math.round(observed.dy * zoom);
        if (observed.hit && (offset === undefined || Math.abs(dx) <= 1)) return;
        if (attempt === 2 || (!dx && !dy))
          throw new Error('Native pointer missed ' + JSON.stringify({ phase, point, observed }));
        x += dx;
        y += dy;
        await host.evaluate((type) => {
          window.nativeTransferPointer[type] = null;
        }, eventType);
        child.stdin.write(x + ' ' + y + '\n');
      }
    }
    await reach('source', source, 'mousemove', start);
    child.stdin.write('d\n');
    await reach('hover', target, 'dragover', end, options.offset);
    await page.evaluate(() => {
      const at = window.nativeTransferPointer.dragover;
      window.nativeTransferAim.beforeRelease = {
        x: at?.x,
        y: at?.y,
        target: at?.name,
        types: at?.types,
        status: [...document.querySelectorAll('[role="status"]')]
          .map((el) => el.textContent)
          .filter(Boolean),
      };
    });
    if (options.onHover) await options.onHover();
    child.stdin.end(options.cancel ? 'c\n' : 'd\n');
    const [status] = await exited;
    assert.equal(status, 0, 'native input exit code');
  } finally {
    clearTimeout(timer);
    if (!child.stdin.writableEnded) child.stdin.end('c\n');
    output.close();
  }
  if (!options.cancel && !options.expectRejection) {
    await until(
      'the target must receive a trusted native drop',
      () => page.evaluate(() => window.nativeTransferTrace),
      (events) => events.filter((e) => e.type === 'drop' && e.trusted).length === before + 1,
    );
  }
}
