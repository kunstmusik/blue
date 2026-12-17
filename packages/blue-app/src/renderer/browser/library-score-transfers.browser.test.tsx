import { act, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { BlueData, PolyObject, SoundLayer, TrackLayerGroup } from '@blue/data';
import { afterEach, expect, it, vi } from 'vite-plus/test';
import { commands, page, userEvent } from 'vite-plus/test/browser';
import { createProjectEditorSnapshot } from '../../shared/project-editor';
import { applyScoreObjectPatch } from '../../shared/project-editor/patch-score';
import type {
  LibraryBrowseNode,
  LibraryServiceSnapshot,
  LibraryTransferPreviewRequest,
  SharedLibraryClipboard,
} from '../../shared/unified-library';
import LibrariesPanel from '../components/workbench/panels/LibrariesPanel';
import ScorePanel from '../components/workbench/panels/ScorePanel';
import { clipTransferGesture } from '../components/workbench/panels/clips/clip-transfers';
import { HostDocumentContext } from '../hooks/use-host-document';
import { useLibraryStore } from '../stores/library-store';
import { acceptProjectDocumentRevision, useProjectStore } from '../stores/project-store';
import { useSoundObjectClipboardIntent } from '../stores/sound-object-clipboard-intent';
import '../styles/index.css';

const sessionId = 84;
const documentId = 'library-score-transfer';
const hostName = 'library-score-transfers';
const name = 'Library motif';
const node: LibraryBrowseNode = {
  nodeId: 'motif',
  parentId: 'root-soundObject',
  key: { scope: 'user', libraryType: 'soundObject', nodeId: 'motif' },
  scope: 'user',
  libraryType: 'soundObject',
  nodeKind: 'item',
  displayName: name,
  breadcrumb: ['SoundObjects', name],
  objectType: 'GenericScore',
  revision: 1,
  hasChildren: false,
};
const roots: Root[] = [];
let popout: Window | null = null;

function mount(host: Document, component: ReactNode, width: string, height: string) {
  const container = host.body.appendChild(host.createElement('div'));
  Object.assign(container.style, { width, height, display: 'inline-block', verticalAlign: 'top' });
  const root = createRoot(container);
  roots.push(root);
  act(() =>
    root.render(
      <HostDocumentContext.Provider value={host}>{component}</HostDocumentContext.Provider>,
    ),
  );
}

function openDetachedScore() {
  popout = window.open('about:blank', hostName, 'popup,width=1000,height=550');
  expect(popout).toBeTruthy();
  const host = popout!.document;
  for (const stylesheet of document.head.querySelectorAll('style, link[rel="stylesheet"]')) {
    host.head.appendChild(stylesheet.cloneNode(true));
  }
  return host;
}

function setup() {
  const data = new BlueData();
  const score = data.getScore();
  const tracks = new TrackLayerGroup();
  tracks.newLayerAt(0).setName('Track layer');
  const sounds = new PolyObject();
  sounds.push(new SoundLayer());
  score.length = 0;
  score.push(tracks, sounds);
  score.getTimeState().setSnapEnabled(true);

  let revision = 1;
  const snapshot = () => createProjectEditorSnapshot(data, null, sessionId, documentId);
  useProjectStore.getState().setProjectInfo(snapshot());
  acceptProjectDocumentRevision(sessionId, revision);

  function librarySnapshot(clipboard: SharedLibraryClipboard | null): LibraryServiceSnapshot {
    return {
      phase: 'ready',
      contentRevision: 1,
      migrationState: 'never',
      userItemCounts: { instrument: 0, udo: 0, soundObject: 1, effect: 0 },
      projectSessionId: sessionId,
      writable: true,
      clipboard,
    };
  }
  let publishLibrarySnapshot: ((event: LibraryServiceSnapshot) => void) | undefined;
  const setLibraryClipboard = vi.fn(async (clipboard: SharedLibraryClipboard | null) => {
    publishLibrarySnapshot?.(librarySnapshot(clipboard));
    return true;
  });
  const preview = vi.fn(async (request: LibraryTransferPreviewRequest) => ({
    ok: true,
    value: {
      previewToken: String(preview.mock.calls.length),
      item: { displayName: name },
      target: request.target,
      requestedMode: 'independent',
      allowedModes: ['independent'],
      canApply: true,
      blockingReasons: [],
    },
  }));
  const apply = vi.fn(async (token: string) => {
    const { target } = preview.mock.calls[Number(token) - 1]![0];
    if (target.kind !== 'score') throw new Error('Expected a Score destination.');
    expect(target.projectRevision).toBe(revision);
    const { rootGroupId, layerId, startTime } = target.location;
    const group = snapshot().score!.layerGroups.find(({ groupId }) => groupId === rootGroupId);
    const insertedIdentity = `motif-${token}`;
    expect(
      applyScoreObjectPatch(data, {
        type: 'addScoreObjects',
        groupId: rootGroupId,
        objects: [
          {
            selectionId: insertedIdentity,
            layerIndex: group!.layers.findIndex((layer) => layer.layerId === layerId),
            objectType: 'GenericScore',
            name,
            startBeats: startTime,
            durationBeats: 1,
          },
        ],
      }),
    ).toBe(true);
    revision++;
    acceptProjectDocumentRevision(sessionId, revision);
    useProjectStore.getState().refreshFromCanonical(snapshot(), true);
    return {
      ok: true,
      value: { insertedIdentity, message: 'SoundObject added.' },
    };
  });
  const beginLibraryDrag = vi.fn(async ({ dragSessionId }: { dragSessionId: string }) => ({
    ok: true,
    value: { dragSessionId, libraryType: 'soundObject', sourceScope: 'user' },
  }));
  const api = {
    getLibraryServiceSnapshot: vi.fn(async () => librarySnapshot(null)),
    onLibraryServiceSnapshot: vi.fn((fn: typeof publishLibrarySnapshot) => {
      publishLibrarySnapshot = fn;
      return () => {
        publishLibrarySnapshot = undefined;
      };
    }),
    onLibraryChanged: vi.fn(() => () => {}),
    browseLibraries: vi.fn(async ({ parent }: { parent: { libraryType: string } }) => ({
      ok: true,
      value: {
        parent: {
          nodeId: `root-${parent.libraryType}`,
          key: null,
          scope: 'user',
          libraryType: parent.libraryType,
          nodeKind: 'root',
          displayName: parent.libraryType === 'soundObject' ? 'SoundObjects' : parent.libraryType,
          hasChildren: parent.libraryType === 'soundObject',
        },
        contentRevision: 1,
        children: parent.libraryType === 'soundObject' ? [node] : [],
        nextCursor: null,
      },
    })),
    setLibraryClipboard,
    beginLibraryDrag,
    cancelLibraryDrag: vi.fn(async () => undefined),
    previewLibraryTransfer: preview,
    applyLibraryTransfer: apply,
  };
  vi.stubGlobal('blueAPI', api);
  return { setLibraryClipboard, beginLibraryDrag, preview, apply, score: snapshot().score! };
}

afterEach(() => {
  clipTransferGesture.cancel();
  act(() => {
    while (roots.length) roots.pop()!.unmount();
    useProjectStore.getState().clearProject();
    useLibraryStore.getState().reset();
    useSoundObjectClipboardIntent.setState({ latest: null });
  });
  popout?.close();
  popout = null;
  document.body.replaceChildren();
  vi.unstubAllGlobals();
});

function findMenuItem(host: Document, name: string) {
  return Array.from(host.querySelectorAll<HTMLElement>('[role="menuitem"]')).find((item) =>
    item.textContent?.trim().startsWith(name),
  );
}

it.each(['docked', 'detached'] as const)(
  'pastes and drops a Libraries SoundObject on both %s timeline layer types',
  async (layout) => {
    const fixture = setup();
    const host = layout === 'detached' ? openDetachedScore() : document;
    await act(async () => {
      mount(document, <LibrariesPanel />, '260px', '450px');
      mount(host, <ScorePanel />, layout === 'docked' ? '990px' : '100%', '450px');
    });
    const source = page.getByRole('treeitem', { name: /^Library motif$/ });
    await act(async () => page.getByRole('button', { name: 'Expand SoundObjects' }).click());
    await act(async () => source.click({ button: 'right' }));
    await act(async () => page.getByRole('menuitem', { name: 'Copy', exact: true }).click());
    expect(fixture.setLibraryClipboard).toHaveBeenCalledOnce();
    expect(fixture.beginLibraryDrag).not.toHaveBeenCalled();

    for (const [index, group] of fixture.score.layerGroups.entries()) {
      const selector = `[data-group-id="${group.groupId}"]`;
      const canvas = host.querySelector<HTMLElement>(`.score-timeline-scroll ${selector}`)!;
      expect(canvas).toBeTruthy();
      const canvasBounds = canvas.getBoundingClientRect();
      const view = host.defaultView!;
      const point = { clientX: canvasBounds.left + 235, clientY: canvasBounds.top + 8 };
      const openMenu = async () => {
        await act(async () => {
          if (host === document) {
            await page
              .elementLocator(canvas)
              .click({ button: 'right', position: { x: 235, y: 8 } });
          } else {
            canvas.dispatchEvent(
              new view.MouseEvent('contextmenu', {
                ...point,
                button: 2,
                bubbles: true,
                cancelable: true,
              }),
            );
          }
        });
      };
      await openMenu();
      await vi.waitFor(() => expect(findMenuItem(host, 'Paste')).toBeTruthy());
      if (host !== document) {
        expect(document.querySelector('[role="menu"]')).toBeNull();
        await act(async () => commands.pressPopoutKey(hostName, 'Escape'));
        await vi.waitFor(() => expect(host.querySelector('[role="menu"]')).toBeNull());
        await openMenu();
      }
      await act(async () => {
        const paste = findMenuItem(host, 'Paste')!;
        if (host === document) await page.elementLocator(paste).click();
        else paste.click();
      });
      await vi.waitFor(() => expect(fixture.apply).toHaveBeenCalledTimes(index * 2 + 1));
      expect(fixture.preview).toHaveBeenLastCalledWith({
        mode: 'independent',
        source: {
          kind: 'clipboard',
          source: {
            kind: 'userNode',
            libraryType: 'soundObject',
            nodeId: node.nodeId,
            revision: 1,
          },
        },
        target: {
          kind: 'score',
          projectSessionId: sessionId,
          projectRevision: index * 2 + 1,
          timeContextRevision: String(index * 2 + 1),
          location: {
            rootGroupId: group.groupId,
            containerPath: [],
            layerId: group.layers[0]!.layerId,
            startTime: 2,
          },
        },
      });

      if (host === document) {
        await act(async () =>
          source.dropTo(page.elementLocator(canvas), { targetPosition: { x: 455, y: 8 } }),
        );
      } else {
        // Playwright dragTo requires both locators in the same page.
        const dragData = new DataTransfer();
        const row = source.element();
        const payload = {
          clientX: canvasBounds.left + 455,
          clientY: point.clientY,
          dataTransfer: dragData,
          bubbles: true,
          cancelable: true,
        };
        await act(async () => {
          row.dispatchEvent(new DragEvent('dragstart', { bubbles: true, dataTransfer: dragData }));
          const hover = new view.DragEvent('dragover', payload);
          canvas.dispatchEvent(hover);
          expect(hover.defaultPrevented).toBe(true);
          canvas.dispatchEvent(new view.DragEvent('drop', payload));
          row.dispatchEvent(new DragEvent('dragend', { bubbles: true, dataTransfer: dragData }));
        });
      }
      await vi.waitFor(() => expect(fixture.apply).toHaveBeenCalledTimes(index * 2 + 2));
      expect(fixture.preview).toHaveBeenLastCalledWith(
        expect.objectContaining({
          source: {
            kind: 'drag',
            dragSessionId: fixture.beginLibraryDrag.mock.calls[index]?.[0].dragSessionId,
          },
          target: {
            kind: 'score',
            projectSessionId: sessionId,
            projectRevision: index * 2 + 2,
            timeContextRevision: String(index * 2 + 2),
            location: {
              rootGroupId: group.groupId,
              containerPath: [],
              layerId: group.layers[0]!.layerId,
              startTime: 4,
            },
          },
        }),
      );
      expect(canvas.textContent?.match(/Library motif/g)).toHaveLength(2);

      // The same location now opens the object menu. Paste should still be
      // available as a separate action from replacing the selected object.
      await openMenu();
      await vi.waitFor(() => expect(findMenuItem(host, 'Replace with SoundObject')).toBeTruthy());
      expect(findMenuItem(host, 'Paste')?.hasAttribute('data-disabled')).toBe(false);
      await act(async () => {
        if (host === document) await userEvent.keyboard('{Escape}');
        else await commands.pressPopoutKey(hostName, 'Escape');
      });
      await vi.waitFor(() => expect(host.querySelector('[role="menu"]')).toBeNull());
    }
    expect(fixture.beginLibraryDrag).toHaveBeenCalledTimes(2);
  },
);
