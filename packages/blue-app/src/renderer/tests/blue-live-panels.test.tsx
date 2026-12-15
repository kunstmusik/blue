import { createBlueLiveEditorTargetSnapshot } from '../../shared/project-editor';
// @vitest-environment jsdom

import React from 'react';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import LiveSpaceTab from '../components/workbench/panels/blue-live/LiveSpaceTab';
import LiveCodeTab from '../components/workbench/panels/blue-live/LiveCodeTab';
import BlueLivePanel from '../components/workbench/panels/BlueLivePanel';
import {
  __testAwaitPendingPatches,
  __testClearPendingPatches,
  __testFlushPendingPatches,
  acceptProjectDocumentRevision,
  getProjectDocumentRevision,
  useProjectStore,
} from '../stores/project-store';
import { createEmptyProjectEditorSnapshot } from '../../shared/project-editor';
import type { BlueLiveProjectSnapshot } from '../../shared/project-editor';
import { GenericScore, Machine, PolyObject } from '@blue/data';
import { useBlueLiveStore } from '../stores/blue-live-store';
import { useScoreSelectionStore } from '../stores/score-selection-store';
import { useWorkbenchStore } from '../stores/workbench-store';
import { useLibraryStore } from '../stores/library-store';
import { HostDocumentContext } from '../hooks/use-host-document';

const showClipDestination = vi.hoisted(() =>
  vi.fn<(props: { onClose: () => void }) => null>(() => null),
);
vi.mock('../components/workbench/panels/clips/ClipDestinationDialog', () => ({
  default: showClipDestination,
}));

function makeBlueLiveSnapshot(): BlueLiveProjectSnapshot {
  const scoreXml = new GenericScore().saveAsXML().toXml();
  return {
    tempo: 120,
    repeat: 4,
    repeatEnabled: false,
    commandLine: '',
    commandLineEnabled: false,
    commandLineOverride: false,
    liveCodeText: '',
    bins: {
      rows: 2,
      columns: 3,
      cells: [
        [
          {
            uniqueId: 'obj1',
            displayName: 'OSC1',
            enabled: true,
            keyTrigger: 0,
            midiTrigger: 0,
            soundObjectType: 'GenericScore',
            hasSoundObject: true,
            serializedXml: scoreXml,
          },
          {
            uniqueId: 'obj2',
            displayName: 'OSC2',
            enabled: false,
            keyTrigger: 0,
            midiTrigger: 0,
            soundObjectType: 'GenericScore',
            hasSoundObject: true,
            serializedXml: scoreXml,
          },
        ],
        [
          null,
          {
            uniqueId: 'obj3',
            displayName: 'FX1',
            enabled: false,
            keyTrigger: 0,
            midiTrigger: 0,
            soundObjectType: 'GenericScore',
            hasSoundObject: true,
            serializedXml: scoreXml,
          },
        ],
        [
          {
            uniqueId: 'obj4',
            displayName: 'SUB1',
            enabled: true,
            keyTrigger: 0,
            midiTrigger: 0,
            soundObjectType: 'GenericScore',
            hasSoundObject: true,
            serializedXml: scoreXml,
          },
          null,
        ],
      ],
    },
    sets: [
      { name: 'Set A', liveObjectIds: ['obj1', 'obj4'] },
      { name: 'Set B', liveObjectIds: ['obj2'] },
    ],
  };
}

function seedProject(blueLive?: BlueLiveProjectSnapshot): void {
  const snapshot = createEmptyProjectEditorSnapshot();
  useProjectStore.getState().setProjectInfo({
    title: 'BlueLive Test',
    author: 'Test',
    sampleRate: '44100',
    version: '2.10.0',
    filePath: '/test.blue',
    loaded: true,
    globalOrc: snapshot.globalOrc,
    globalSco: snapshot.globalSco,
    orchestra: { ...snapshot.orchestra, loaded: true },
    projectProperties: snapshot.projectProperties,
    transport: snapshot.transport,
  });

  if (blueLive) {
    useProjectStore.setState({ blueLive });
  }
}

let container: HTMLDivElement;
let root: Root;
const originalOpenPanel = useWorkbenchStore.getState().openPanel;
const originalLibraryActions = {
  captureBlueLiveSoundObject: useLibraryStore.getState().captureBlueLiveSoundObject,
  transferToProject: useLibraryStore.getState().transferToProject,
};
const captureBlueLiveSoundObject = vi.fn().mockResolvedValue(true);
const transferToProject = vi.fn().mockResolvedValue(true);

async function openCellMenu(column: number, row: number): Promise<HTMLElement> {
  const cell = container.querySelector(
    `[data-blue-live-cell][data-column="${column}"][data-row="${row}"]`,
  ) as HTMLElement;
  await act(async () => {
    cell.dispatchEvent(
      new MouseEvent('contextmenu', {
        bubbles: true,
        cancelable: true,
        button: 2,
        clientX: 20,
        clientY: 20,
      }),
    );
    await Promise.resolve();
  });
  return document.body.querySelector('[data-blue-live-cell-menu]') as HTMLElement;
}

async function selectMenuItem(label: string): Promise<void> {
  const item = Array.from(document.body.querySelectorAll('[role="menuitem"]')).find(
    (candidate) => candidate.textContent?.trim() === label,
  ) as HTMLElement;
  const PointerEventCtor = window.PointerEvent ?? MouseEvent;
  await act(async () => {
    item.dispatchEvent(new PointerEventCtor('pointermove', { bubbles: true }));
    item.dispatchEvent(new PointerEventCtor('pointerdown', { bubbles: true, button: 0 }));
    item.dispatchEvent(new PointerEventCtor('pointerup', { bubbles: true, button: 0 }));
    item.dispatchEvent(new MouseEvent('click', { bubbles: true, button: 0 }));
    await Promise.resolve();
  });
}

beforeEach(() => {
  container = document.createElement('div');
  document.body.appendChild(container);
  root = createRoot(container);
  useProjectStore.getState().clearProject();
  useScoreSelectionStore.getState().clearClipboard();
  useScoreSelectionStore.getState().clearSelection();
  useWorkbenchStore.setState({ openPanel: originalOpenPanel });
  captureBlueLiveSoundObject.mockClear();
  transferToProject.mockClear();
  useLibraryStore.setState({
    clipboard: null,
    captureBlueLiveSoundObject,
    transferToProject,
  });
});

afterEach(() => {
  useWorkbenchStore.setState({ openPanel: originalOpenPanel });
  useLibraryStore.setState({ ...originalLibraryActions, clipboard: null });
  act(() => {
    root.unmount();
  });
  container.remove();
});

describe('Blue Live panel tab render tests (T045)', () => {
  it('LiveSpaceTab renders no-project message without project', () => {
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });
    expect(container.textContent).toContain('No project loaded');
  });

  it('LiveSpaceTab renders grid with project loaded', () => {
    seedProject(makeBlueLiveSnapshot());
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });
    expect(container.textContent).toContain('Saved Sets');
    expect(container.textContent).toContain('OSC1');
    expect(container.textContent).toContain('FX1');
  });

  it('LiveCodeTab renders no-project message without project', () => {
    act(() => {
      root.render(<LiveCodeTab />);
    });
    expect(container.textContent).toContain('No project loaded');
  });

  it('LiveCodeTab renders editor with project loaded', () => {
    seedProject(makeBlueLiveSnapshot());
    act(() => {
      root.render(<LiveCodeTab />);
    });
    expect(container.textContent).toContain('Live Code');
    expect(container.textContent).toContain('Project Audio');
    expect(container.textContent).not.toMatch(/stop any Score|start Blue Live/i);
  });

  it.each([
    ['options', 'Live Space'],
    ['liveCode', 'Live Code'],
  ])('restores the %s tab to %s without exposing legacy options', (savedTab, activeLabel) => {
    seedProject(makeBlueLiveSnapshot());
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <BlueLivePanel restoredTab={savedTab} />
        </HostDocumentContext.Provider>,
      );
    });
    expect(container.querySelector('button[aria-pressed="true"]')?.textContent).toBe(activeLabel);
    expect(container.textContent).not.toMatch(/Options|Command Line|Recompile/);
  });

  it('LiveSpaceTab exposes global Repeat count and enable controls', () => {
    seedProject(makeBlueLiveSnapshot());
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });
    const buttons = container.querySelectorAll('button');
    const texts = Array.from(buttons).map((b) => b.textContent);
    const repeatInput = container.querySelector<HTMLInputElement>(
      'input[aria-label="Repeat every (quarter-note beats)"]',
    );
    const repeatButton = Array.from(buttons).find(
      (button) => button.getAttribute('aria-label') === 'Repeat',
    );
    expect(repeatInput?.value).toBe('4');
    expect(repeatButton).toBeDefined();
    expect(repeatButton?.getAttribute('aria-pressed')).toBe('false');

    act(() => repeatButton?.click());

    expect(useProjectStore.getState().blueLive?.repeatEnabled).toBe(true);
    expect(repeatButton?.getAttribute('aria-pressed')).toBe('true');
    expect(texts).toContain('Trigger');
  });

  it('keeps a clean project clean when Project Audio refuses to arm Repeat', async () => {
    seedProject(makeBlueLiveSnapshot());
    useBlueLiveStore.setState({ running: true, sessionId: 2, repeatArmed: false });
    const setBlueLiveRepeat = vi.fn().mockResolvedValue({ ok: false, message: 'Audio changed' });
    vi.stubGlobal('blueAPI', { ...window.blueAPI, setBlueLiveRepeat });
    try {
      act(() =>
        root.render(
          <HostDocumentContext.Provider value={document}>
            <LiveSpaceTab />
          </HostDocumentContext.Provider>,
        ),
      );
      const repeat = container.querySelector<HTMLButtonElement>('button[aria-label="Repeat"]')!;
      expect(useProjectStore.getState().isDirty).toBe(false);
      await act(async () => repeat.click());
      expect(setBlueLiveRepeat).toHaveBeenCalledOnce();
      expect(useProjectStore.getState().blueLive?.repeatEnabled).toBe(false);
      expect(useProjectStore.getState().isDirty).toBe(false);
      expect(repeat.getAttribute('aria-pressed')).toBe('false');
      expect(container.textContent).toContain('Audio changed');
    } finally {
      act(() => useBlueLiveStore.getState().reset());
      vi.unstubAllGlobals();
    }
  });

  it('LiveSpaceTab renders saved sets', () => {
    seedProject(makeBlueLiveSnapshot());
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });
    expect(container.textContent).toContain('Set A');
    expect(container.textContent).toContain('Set B');
  });

  it('LiveSpaceTab uses semantic roles for headings, annotations, and cell values', () => {
    seedProject(makeBlueLiveSnapshot());
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    const savedSetsHeading = container.querySelector(
      '[data-blue-live-saved-sets-heading]',
    ) as HTMLElement;
    expect(savedSetsHeading.style.fontSize).toBe('var(--text-role-headline)');
    expect(savedSetsHeading.style.lineHeight).toBe('var(--text-role-headline--line-height)');
    expect(savedSetsHeading.style.fontWeight).toBe('700');

    const columnHeaders = Array.from(
      container.querySelectorAll('[data-blue-live-column-header]'),
    ) as HTMLElement[];
    expect(columnHeaders).toHaveLength(3);
    for (const header of columnHeaders) {
      expect(header.style.fontSize).toBe('var(--text-role-headline)');
      expect(header.style.lineHeight).toBe('var(--text-role-headline--line-height)');
      expect(header.style.fontWeight).toBe('700');
    }

    const rowLabels = Array.from(
      container.querySelectorAll('[data-blue-live-row-label]'),
    ) as HTMLElement[];
    expect(rowLabels).toHaveLength(2);
    for (const label of rowLabels) {
      expect(label.style.fontSize).toBe('var(--text-role-subheadline)');
      expect(label.style.lineHeight).toBe('var(--text-role-subheadline--line-height)');
    }

    const cell = container.querySelector(
      '[data-blue-live-cell][data-column="0"][data-row="0"]',
    ) as HTMLElement;
    expect(cell.style.fontSize).toBe('var(--text-role-body)');
    expect(cell.style.lineHeight).toBe('var(--text-role-body--line-height)');
  });

  it('publishes a populated Live cell to the shared editor/properties selection and activates the editor', () => {
    const openPanel = vi.fn();
    useWorkbenchStore.setState({ openPanel });
    seedProject(makeBlueLiveSnapshot());
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    const cell = container.querySelector(
      '[data-blue-live-cell][data-column="0"][data-row="0"]',
    ) as HTMLElement;
    act(() => {
      cell.click();
    });

    expect(useScoreSelectionStore.getState().selectedObjectIds).toEqual(new Set(['obj1']));
    expect(useScoreSelectionStore.getState().selectedObjectTarget).toMatchObject({
      selectionId: 'obj1',
      selectedObjectType: 'GenericScore',
      editorObjectType: 'GenericScore',
      ownerKind: 'blueLive',
      displayContext: 'blueLive',
      blueLive: {
        liveObjectId: 'obj1',
        column: 0,
        row: 0,
      },
    });
    expect(openPanel).toHaveBeenCalledWith('ScoreObjectEditorTopComponent');
    expect(openPanel).not.toHaveBeenCalledWith('SoundObjectPropertiesTopComponent');
  });

  it('clears the shared editor/properties selection when an empty Live cell is selected', () => {
    const openPanel = vi.fn();
    useWorkbenchStore.setState({ openPanel });
    seedProject(makeBlueLiveSnapshot());
    useScoreSelectionStore.getState().select('prior-score-object', false);
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    const emptyCell = container.querySelector(
      '[data-blue-live-cell][data-column="1"][data-row="0"]',
    ) as HTMLElement;
    act(() => {
      emptyCell.click();
    });

    expect(useScoreSelectionStore.getState().selectedObjectIds.size).toBe(0);
    expect(useScoreSelectionStore.getState().selectedObjectTarget).toBeNull();
    expect(openPanel).not.toHaveBeenCalled();
  });

  it('LiveSpaceTab omits the non-Java row/column button strip', () => {
    seedProject(makeBlueLiveSnapshot());
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });
    expect(container.textContent).not.toContain('+Row Top');
    expect(container.textContent).not.toContain('+Row Bottom');
    expect(container.textContent).not.toContain('−Row');
    expect(container.textContent).not.toContain('+Col Left');
    expect(container.textContent).not.toContain('+Col Right');
    expect(container.textContent).not.toContain('−Col');
  });

  it('opens the cell context menu on the right-clicked cell', async () => {
    seedProject(makeBlueLiveSnapshot());
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });
    const menu = await openCellMenu(1, 0);
    expect(menu).not.toBeNull();
    const labels = Array.from(menu.querySelectorAll('[role="menuitem"]')).map(
      (item) => item.getAttribute('aria-label') ?? item.textContent?.trim(),
    );
    expect(labels).toEqual([
      'Add SoundObject',
      'Remove',
      'Cut',
      'Copy',
      'Copy to Clips…',
      'Paste',
      'Insert Row Before',
      'Insert Row After',
      'Remove Row',
      'Insert Column Before',
      'Insert Column After',
      'Remove Column',
    ]);
    expect(menu.querySelectorAll('[role="separator"]')).toHaveLength(3);
    expect(menu.textContent).not.toContain('+Row Top');
    const byLabel = (label: string) =>
      Array.from(menu.querySelectorAll('[role="menuitem"]')).find(
        (item) => item.textContent?.trim() === label,
      );
    expect(byLabel('Remove')?.hasAttribute('data-disabled')).toBe(true);
    expect(byLabel('Cut')?.hasAttribute('data-disabled')).toBe(true);
    expect(byLabel('Copy')?.hasAttribute('data-disabled')).toBe(true);
    expect(menu.querySelector('[aria-label="Copy to Clips…"]')?.getAttribute('aria-disabled')).toBe(
      'true',
    );
    expect(byLabel('Paste')?.hasAttribute('data-disabled')).toBe(true);
    expect(byLabel('Remove Row')?.hasAttribute('data-disabled')).toBe(false);
    expect(byLabel('Remove Column')?.hasAttribute('data-disabled')).toBe(false);
  });

  it('copies another Live Space cell without changing Trigger Selected, Sets or the clipboard', async () => {
    const trigger = vi.fn().mockResolvedValue({
      ok: true,
      status: 'submitted',
      targetCount: 1,
      noteCount: 1,
      documentRevision: 0,
      blueLiveSessionId: 1,
    });
    vi.stubGlobal('blueAPI', { triggerBlueLiveObjects: trigger });
    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    useBlueLiveStore.setState({ running: true, status: 'running' });
    const live = makeBlueLiveSnapshot();
    seedProject(live);
    const flushPendingPatches = useProjectStore.getState().flushPendingPatches;
    useProjectStore.setState({ flushPendingPatches: vi.fn().mockResolvedValue(undefined) });
    try {
      act(() =>
        root.render(
          <HostDocumentContext.Provider value={document}>
            <LiveSpaceTab />
          </HostDocumentContext.Provider>,
        ),
      );
      const selected = container.querySelector<HTMLElement>(
        '[data-blue-live-cell][data-column="0"][data-row="0"]',
      )!;
      act(() => selected.click());
      const clipboard = useScoreSelectionStore.getState().clipboard;
      await openCellMenu(2, 0);
      await selectMenuItem('Copy to Clips…');
      expect(showClipDestination).toHaveBeenCalledWith(
        expect.objectContaining({
          source: { kind: 'blueLive', liveObjectId: 'obj4' },
        }),
        undefined,
      );
      const props = showClipDestination.mock.lastCall![0];
      act(() => props.onClose());
      expect(useProjectStore.getState().blueLive).toBe(live);
      expect(useScoreSelectionStore.getState().clipboard).toBe(clipboard);
      expect(useScoreSelectionStore.getState().selectedObjectIds).toEqual(new Set(['obj1']));
      const triggerSelected = [...container.querySelectorAll('button')].find(
        (button) => button.textContent === 'Trigger Selected',
      )!;
      await act(async () => triggerSelected.click());
      expect(trigger).toHaveBeenCalledWith({ mode: 'selected', liveObjectId: 'obj1' });
    } finally {
      useProjectStore.setState({ flushPendingPatches });
      act(() => useBlueLiveStore.getState().reset());
      vi.unstubAllGlobals();
    }
  });

  it('disables removal of the final row and column', async () => {
    const snapshot = makeBlueLiveSnapshot();
    snapshot.bins = { rows: 1, columns: 1, cells: [[null]] };
    seedProject(snapshot);
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });
    const menu = await openCellMenu(0, 0);
    const byLabel = (label: string) =>
      Array.from(menu.querySelectorAll('[role="menuitem"]')).find(
        (item) => item.textContent?.trim() === label,
      );
    expect(byLabel('Remove Row')?.hasAttribute('data-disabled')).toBe(true);
    expect(byLabel('Remove Column')?.hasAttribute('data-disabled')).toBe(true);
  });

  it('uses the shared ScoreObject clipboard for Live Space copy and paste eligibility', async () => {
    seedProject(makeBlueLiveSnapshot());
    useScoreSelectionStore.getState().copySelected([
      {
        objectId: 'score-copy',
        objectType: 'GenericScore',
        name: 'Score phrase',
        startBeats: 4,
        durationBeats: 2,
        backgroundColor: -1,
        isContainer: false,
        layerIndex: 0,
        groupId: 'score-root',
        serializedXml: new GenericScore().saveAsXML().toXml(),
      },
    ]);
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });
    await openCellMenu(1, 0);
    const paste = Array.from(document.body.querySelectorAll('[role="menuitem"]')).find(
      (item) => item.textContent?.trim() === 'Paste',
    );
    expect(paste?.hasAttribute('data-disabled')).toBe(false);
    await selectMenuItem('Paste');

    const pasted = useProjectStore.getState().blueLive!.bins.cells[1]![0]!;
    expect(pasted).not.toBeNull();
    expect(pasted.uniqueId).not.toBe('score-copy');
    expect(pasted.soundObjectType).toBe('GenericScore');
    expect(pasted.startBeats).toBe(0);
  });

  it.each(['AUDIO', 'BOTH', 'nested'] as const)(
    'reports %s Machine clipboard rejection without replacing a cell',
    async (mode) => {
      seedProject(makeBlueLiveSnapshot());
      const machine = new Machine();
      machine.setOutputMode(mode === 'nested' ? 'AUDIO' : mode);
      const container = new PolyObject();
      container.newLayerAt(0).push(machine);
      const source = mode === 'nested' ? container : machine;
      useScoreSelectionStore.getState().copySelected([
        {
          objectId: 'private',
          objectType: source.constructor.name,
          name: 'Private',
          startBeats: 0,
          durationBeats: 4,
          backgroundColor: -1,
          isContainer: mode === 'nested',
          layerIndex: 0,
          groupId: 'root',
          serializedXml: source.saveAsXML().toXml(),
        },
      ]);
      const before = structuredClone(useProjectStore.getState().blueLive);
      const selected = useScoreSelectionStore.getState().selectedObjectIds;
      act(() =>
        root.render(
          <HostDocumentContext.Provider value={document}>
            <LiveSpaceTab />
          </HostDocumentContext.Provider>,
        ),
      );
      await openCellMenu(1, 0);
      await selectMenuItem('Paste');
      expect(document.body.textContent).toMatch(/Live Space supports Machines with Score output/);
      expect(useProjectStore.getState().blueLive).toEqual(before);
      expect(useScoreSelectionStore.getState().selectedObjectIds).toBe(selected);
    },
  );

  it('hydrates an unhydrated ScoreObject clipboard entry on demand when pasting into Live Space', async () => {
    seedProject(makeBlueLiveSnapshot());
    const score = new GenericScore();
    score.setName('Hydrated Phrase');
    const scoreXml = score.saveAsXML().toXml();
    const readScoreObjectXml = vi.fn().mockResolvedValue(scoreXml);
    const previousBlueApi = (window as unknown as { blueAPI?: unknown }).blueAPI;
    (window as unknown as { blueAPI: { readScoreObjectXml: typeof readScoreObjectXml } }).blueAPI =
      {
        readScoreObjectXml,
      };

    try {
      useScoreSelectionStore.getState().copySelected([
        {
          objectId: 'score-copy-lazy',
          objectType: 'GenericScore',
          name: 'Hydrated Phrase',
          startBeats: 4,
          durationBeats: 2,
          backgroundColor: -1,
          isContainer: false,
          layerIndex: 0,
          groupId: 'score-root',
          editorTarget: {
            selectionId: 'score-copy-lazy',
            selectedObjectType: 'GenericScore',
            editorObjectType: 'GenericScore',
            ownerKind: 'timeline',
            displayContext: 'timeline',
            timeline: {
              rootGroupId: 'score-root',
              containerPath: [],
              layerId: 'layer-1',
            },
            supportsTimeBehavior: true,
            supportsRepeatPoint: true,
            supportsNoteProcessorChain: true,
          },
        },
      ]);
      act(() => {
        root.render(
          <HostDocumentContext.Provider value={document}>
            <LiveSpaceTab />
          </HostDocumentContext.Provider>,
        );
      });
      await openCellMenu(1, 0);
      const paste = Array.from(document.body.querySelectorAll('[role="menuitem"]')).find(
        (item) => item.textContent?.trim() === 'Paste',
      );
      expect(paste?.hasAttribute('data-disabled')).toBe(false);
      await selectMenuItem('Paste');

      expect(readScoreObjectXml).toHaveBeenCalledTimes(1);
      const pasted = useProjectStore.getState().blueLive!.bins.cells[1]![0]!;
      expect(pasted).not.toBeNull();
      expect(pasted.soundObjectType).toBe('GenericScore');
      expect(pasted.displayName).toBe('Hydrated Phrase');
    } finally {
      (window as unknown as { blueAPI?: unknown }).blueAPI = previousBlueApi;
    }
  });

  it('disables Live Space Paste for multi-object and unsupported Score buffers', async () => {
    seedProject(makeBlueLiveSnapshot());
    const compatible = {
      objectId: 'score-copy',
      objectType: 'GenericScore',
      name: 'Score phrase',
      startBeats: 0,
      durationBeats: 1,
      backgroundColor: -1,
      isContainer: false,
      layerIndex: 0,
      groupId: 'score-root',
      serializedXml: new GenericScore().saveAsXML().toXml(),
    };
    useScoreSelectionStore
      .getState()
      .copySelected([compatible, { ...compatible, objectId: 'score-copy-2' }]);
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    let menu = await openCellMenu(1, 0);
    let paste = Array.from(menu.querySelectorAll('[role="menuitem"]')).find(
      (item) => item.textContent?.trim() === 'Paste',
    );
    expect(paste?.hasAttribute('data-disabled')).toBe(true);

    useScoreSelectionStore.getState().copySelected([
      {
        ...compatible,
        objectId: 'unsupported',
        objectType: 'Sound',
      },
    ]);
    await act(async () => {
      document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      await Promise.resolve();
    });
    menu = await openCellMenu(1, 0);
    paste = Array.from(menu.querySelectorAll('[role="menuitem"]')).find(
      (item) => item.textContent?.trim() === 'Paste',
    );
    expect(paste?.hasAttribute('data-disabled')).toBe(true);
  });

  it('applies row and column commands relative to the right-clicked cell', async () => {
    seedProject(makeBlueLiveSnapshot());
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    await openCellMenu(1, 1);
    await selectMenuItem('Insert Row Before');
    let bins = useProjectStore.getState().blueLive!.bins;
    expect(bins.rows).toBe(3);
    expect(bins.cells[1]![1]).toBeNull();
    expect(bins.cells[1]![2]?.uniqueId).toBe('obj3');

    await openCellMenu(1, 1);
    await selectMenuItem('Insert Column After');
    bins = useProjectStore.getState().blueLive!.bins;
    expect(bins.columns).toBe(4);
    expect(bins.cells[2]).toEqual([null, null, null]);
    expect(bins.cells[3]![0]?.uniqueId).toBe('obj4');
  });

  it('copies a Live Space SoundObject into the shared Score and Library buffers', async () => {
    seedProject(makeBlueLiveSnapshot());
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    await openCellMenu(0, 0);
    await selectMenuItem('Copy');

    expect(useScoreSelectionStore.getState().clipboard).toEqual([
      expect.objectContaining({
        objectId: 'obj1',
        objectType: 'GenericScore',
        groupId: 'blue-live',
        serializedXml: expect.stringContaining('GenericScore'),
      }),
    ]);
    expect(captureBlueLiveSoundObject).toHaveBeenCalledWith({
      projectSessionId: useProjectStore.getState().sessionId,
      projectRevision: expect.any(Number),
      liveObjectId: 'obj1',
    });
  });

  it('leaves the Live Space cell and prior Score buffer unchanged when portable capture fails', async () => {
    seedProject(makeBlueLiveSnapshot());
    captureBlueLiveSoundObject.mockResolvedValueOnce(false);
    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    await openCellMenu(0, 0);
    await selectMenuItem('Cut');

    expect(useProjectStore.getState().blueLive!.bins.cells[0]?.[0]?.uniqueId).toBe('obj1');
    expect(useScoreSelectionStore.getState().clipboard).toEqual([]);
  });

  it('preserves the Live selection while a library paste is pending and clears it on publication', async () => {
    const snapshot = makeBlueLiveSnapshot();
    seedProject(snapshot);
    const cell = snapshot.bins.cells[0]![0]!;
    useScoreSelectionStore
      .getState()
      .select(cell.uniqueId, false, createBlueLiveEditorTargetSnapshot(cell, 0, 0));
    useLibraryStore.setState({
      clipboard: {
        operation: 'copy',
        source: {
          kind: 'userNode',
          libraryType: 'soundObject',
          nodeId: 'library-sound',
          revision: 4,
        },
        capturedAt: 1,
      },
    });
    act(() => root.render(<LiveSpaceTab />));

    await openCellMenu(0, 0);
    await selectMenuItem('Paste');
    expect(transferToProject).toHaveBeenCalledWith(
      { kind: 'clipboard', source: expect.objectContaining({ nodeId: 'library-sound' }) },
      {
        kind: 'blueLive',
        projectSessionId: useProjectStore.getState().sessionId,
        projectRevision: expect.any(Number),
        liveCell: { column: 0, row: 0, expectedLiveObjectId: cell.uniqueId },
      },
    );
    expect(useScoreSelectionStore.getState().selectedObjectTarget?.blueLive?.liveObjectId).toBe(
      cell.uniqueId,
    );

    const replaced = structuredClone(snapshot);
    replaced.bins.cells[0]![0] = { ...cell, uniqueId: 'replacement' };
    await act(async () =>
      useProjectStore.getState().refreshFromCanonical({ blueLive: replaced } as never, false),
    );
    expect(useScoreSelectionStore.getState().selectedObjectTarget).toBeNull();
  });
});

describe('Live Space grid action tests (T046)', () => {
  it('setCellEnabled patch toggles enabled on a cell', () => {
    seedProject(makeBlueLiveSnapshot());
    const before = useProjectStore.getState().blueLive!;
    expect(before.bins.cells[0][0]!.enabled).toBe(true);

    useProjectStore
      .getState()
      .applyBlueLivePatch({ type: 'setCellEnabled', column: 0, row: 0, enabled: false });

    const after = useProjectStore.getState().blueLive!;
    expect(after.bins.cells[0][0]!.enabled).toBe(false);
  });

  it('insertRow adds a row of null cells', () => {
    seedProject(makeBlueLiveSnapshot());
    const before = useProjectStore.getState().blueLive!;
    expect(before.bins.rows).toBe(2);

    useProjectStore.getState().applyBlueLivePatch({ type: 'insertRow', index: 0 });

    const after = useProjectStore.getState().blueLive!;
    expect(after.bins.rows).toBe(3);
    expect(after.bins.cells[0].length).toBe(3);
  });

  it('removeRow removes the last row', () => {
    seedProject(makeBlueLiveSnapshot());
    useProjectStore.getState().applyBlueLivePatch({ type: 'removeRow', index: 1 });

    const after = useProjectStore.getState().blueLive!;
    expect(after.bins.rows).toBe(1);
  });

  it('insertColumn adds a column of null cells', () => {
    seedProject(makeBlueLiveSnapshot());
    const before = useProjectStore.getState().blueLive!;
    expect(before.bins.columns).toBe(3);

    useProjectStore.getState().applyBlueLivePatch({ type: 'insertColumn', index: 0 });

    const after = useProjectStore.getState().blueLive!;
    expect(after.bins.columns).toBe(4);
  });

  it('removeColumn removes the last column', () => {
    seedProject(makeBlueLiveSnapshot());
    useProjectStore.getState().applyBlueLivePatch({ type: 'removeColumn', index: 2 });

    const after = useProjectStore.getState().blueLive!;
    expect(after.bins.columns).toBe(2);
  });

  it('moveSet reorders saved sets', () => {
    seedProject(makeBlueLiveSnapshot());
    useProjectStore.getState().applyBlueLivePatch({ type: 'moveSet', from: 0, to: 1 });

    const after = useProjectStore.getState().blueLive!;
    expect(after.sets[0].name).toBe('Set B');
    expect(after.sets[1].name).toBe('Set A');
  });

  it('removeSet removes a saved set', () => {
    seedProject(makeBlueLiveSnapshot());
    useProjectStore.getState().applyBlueLivePatch({ type: 'removeSet', index: 0 });

    const after = useProjectStore.getState().blueLive!;
    expect(after.sets).toHaveLength(1);
    expect(after.sets[0].name).toBe('Set B');
  });
});

describe('Live Code editor persistence tests (T047)', () => {
  it('updateLiveCodeText patch persists to store', () => {
    seedProject(makeBlueLiveSnapshot());
    useProjectStore
      .getState()
      .applyBlueLivePatch({ type: 'updateLiveCodeText', text: 'instr 1\n  out aSignal\nendin' });

    const after = useProjectStore.getState().blueLive!;
    expect(after.liveCodeText).toBe('instr 1\n  out aSignal\nendin');
  });

  it('updateLiveCodeText with empty string', () => {
    seedProject(makeBlueLiveSnapshot());
    useProjectStore.getState().applyBlueLivePatch({ type: 'updateLiveCodeText', text: '' });

    const after = useProjectStore.getState().blueLive!;
    expect(after.liveCodeText).toBe('');
  });
});

describe('Options tab patch tests (T048)', () => {
  it('updateOptions patch for commandLine', () => {
    seedProject(makeBlueLiveSnapshot());
    useProjectStore
      .getState()
      .applyBlueLivePatch({ type: 'updateOptions', patch: { commandLine: '-b512' } });

    const after = useProjectStore.getState().blueLive!;
    expect(after.commandLine).toBe('-b512');
  });

  it('updateOptions patch for commandLineEnabled', () => {
    seedProject(makeBlueLiveSnapshot());
    useProjectStore
      .getState()
      .applyBlueLivePatch({ type: 'updateOptions', patch: { commandLineEnabled: true } });

    const after = useProjectStore.getState().blueLive!;
    expect(after.commandLineEnabled).toBe(true);
  });

  it('updateOptions patch for commandLineOverride', () => {
    seedProject(makeBlueLiveSnapshot());
    useProjectStore
      .getState()
      .applyBlueLivePatch({ type: 'updateOptions', patch: { commandLineOverride: true } });

    const after = useProjectStore.getState().blueLive!;
    expect(after.commandLineOverride).toBe(true);
  });

  it('updateTempoRepeat patch for tempo', () => {
    seedProject(makeBlueLiveSnapshot());
    useProjectStore
      .getState()
      .applyBlueLivePatch({ type: 'updateTempoRepeat', patch: { tempo: 140 } });

    const after = useProjectStore.getState().blueLive!;
    expect(after.tempo).toBe(140);
  });

  it('updateTempoRepeat patch for repeat', () => {
    seedProject(makeBlueLiveSnapshot());
    useProjectStore
      .getState()
      .applyBlueLivePatch({ type: 'updateTempoRepeat', patch: { repeat: 8 } });

    const after = useProjectStore.getState().blueLive!;
    expect(after.repeat).toBe(8);
  });

  it('updateTempoRepeat patch for repeatEnabled', () => {
    seedProject(makeBlueLiveSnapshot());
    useProjectStore
      .getState()
      .applyBlueLivePatch({ type: 'updateTempoRepeat', patch: { repeatEnabled: true } });

    const after = useProjectStore.getState().blueLive!;
    expect(after.repeatEnabled).toBe(true);
  });
});

describe('Blue Live trigger routing tests (T049)', () => {
  it('waits for pending edits before Trigger and aborts when acknowledgement fails', async () => {
    const triggerSpy = vi.fn().mockResolvedValue({
      ok: true,
      status: 'submitted',
      targetCount: 2,
      noteCount: 2,
      documentRevision: 0,
      blueLiveSessionId: 1,
    });
    (window as unknown as { blueAPI: unknown }).blueAPI = {
      triggerBlueLiveObjects: triggerSpy,
    };
    seedProject(makeBlueLiveSnapshot());
    let acknowledge = (): void => {};
    const flushPendingPatches = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          acknowledge = resolve;
        }),
    );
    useProjectStore.setState({
      flushPendingPatches,
    } as unknown as Partial<ReturnType<typeof useProjectStore.getState>>);
    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    useBlueLiveStore.setState({ running: true, status: 'running' });

    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });
    const triggerButton = Array.from(container.querySelectorAll('button')).find(
      (button) => button.textContent === 'Trigger',
    );

    act(() => {
      triggerButton?.click();
    });
    expect(flushPendingPatches).toHaveBeenCalledOnce();
    expect(triggerSpy).not.toHaveBeenCalled();

    acknowledge();
    await vi.waitFor(() => {
      expect(triggerSpy).toHaveBeenCalledWith({ mode: 'enabled' });
    });

    flushPendingPatches.mockRejectedValueOnce(new Error('commit failed'));
    triggerSpy.mockClear();
    await act(async () => {
      triggerButton?.click();
      await Promise.resolve();
    });
    expect(triggerSpy).not.toHaveBeenCalled();
    expect(container.textContent).toContain('Could not apply pending edits before trigger');
  });

  it('Trigger button invokes enabled-batch trigger when Blue Live is running', async () => {
    const triggerSpy = vi.fn().mockResolvedValue({
      ok: true,
      status: 'submitted',
      targetCount: 2,
      noteCount: 2,
      documentRevision: 0,
      blueLiveSessionId: 1,
    });
    (window as unknown as { blueAPI: unknown }).blueAPI = {
      triggerBlueLiveObjects: triggerSpy,
    };
    seedProject(makeBlueLiveSnapshot());
    useProjectStore.setState({
      flushPendingPatches: vi.fn().mockResolvedValue(undefined),
    } as unknown as Partial<ReturnType<typeof useProjectStore.getState>>);

    // Mark Blue Live as running so the trigger button is enabled.
    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    useBlueLiveStore.setState({ running: true, status: 'running' });

    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    const buttons = container.querySelectorAll('button');
    const triggerBtn = Array.from(buttons).find((b) => b.textContent === 'Trigger');
    expect(triggerBtn).toBeTruthy();
    expect((triggerBtn as HTMLButtonElement).disabled).toBe(false);

    await act(async () => {
      triggerBtn!.click();
    });
    await vi.waitFor(() => {
      expect(triggerSpy).toHaveBeenCalledWith({ mode: 'enabled' });
    });
  });

  it('Trigger button is disabled when Blue Live is not running', async () => {
    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    useBlueLiveStore.setState({ running: false, status: 'idle' });
    seedProject(makeBlueLiveSnapshot());
    // Blue Live is not running by default (status idle).

    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    const buttons = container.querySelectorAll('button');
    const triggerBtn = Array.from(buttons).find((b) => b.textContent === 'Trigger');
    expect(triggerBtn).toBeTruthy();
    expect((triggerBtn as HTMLButtonElement).disabled).toBe(true);
  });

  it('Trigger Selected button is disabled when no populated cell is selected', async () => {
    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    useBlueLiveStore.setState({ running: false, status: 'idle' });
    seedProject(makeBlueLiveSnapshot());

    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    const buttons = container.querySelectorAll('button');
    const selectedBtn = Array.from(buttons).find((b) => b.textContent === 'Trigger Selected');
    expect(selectedBtn).toBeTruthy();
    expect((selectedBtn as HTMLButtonElement).disabled).toBe(true);
  });

  it('keeps trigger button appearance stable while a request is busy', async () => {
    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    useBlueLiveStore.setState({ running: true, status: 'running' });
    seedProject(makeBlueLiveSnapshot());

    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    const buttons = container.querySelectorAll('button');
    const selectedBtn = Array.from(buttons).find((b) => b.textContent === 'Trigger Selected');
    const triggerBtn = Array.from(buttons).find((b) => b.textContent === 'Trigger');
    const selectedCell = Array.from(container.querySelectorAll('div')).find(
      (element) => element.textContent === 'OSC1',
    );
    expect(selectedBtn).toBeTruthy();
    expect(triggerBtn).toBeTruthy();
    expect(selectedCell).toBeTruthy();

    act(() => {
      selectedCell!.click();
      useBlueLiveStore.getState().setTriggerBusy();
    });

    expect((selectedBtn as HTMLButtonElement).disabled).toBe(true);
    expect((triggerBtn as HTMLButtonElement).disabled).toBe(true);
    expect((selectedBtn as HTMLElement).style.opacity).toBe('1');
    expect((triggerBtn as HTMLElement).style.opacity).toBe('1');

    act(() => {
      useBlueLiveStore.getState().reset();
    });
  });

  it('scopes trigger shortcuts to the focused Live Space and ignores editors', async () => {
    const triggerSpy = vi.fn().mockResolvedValue({
      ok: true,
      status: 'submitted',
      targetCount: 1,
      noteCount: 1,
      documentRevision: 0,
      blueLiveSessionId: 1,
    });
    (window as unknown as { blueAPI: unknown }).blueAPI = {
      triggerBlueLiveObjects: triggerSpy,
    };
    seedProject(makeBlueLiveSnapshot());
    useProjectStore.setState({
      flushPendingPatches: vi.fn().mockResolvedValue(undefined),
    } as unknown as Partial<ReturnType<typeof useProjectStore.getState>>);

    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    useBlueLiveStore.setState({ running: true, status: 'running' });

    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    act(() => {
      window.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 't',
          ctrlKey: true,
          bubbles: true,
        }),
      );
    });
    expect(triggerSpy).not.toHaveBeenCalled();

    const selectedCell = Array.from(container.querySelectorAll('div')).find(
      (element) => element.textContent === 'OSC1',
    );
    expect(selectedCell).toBeTruthy();
    act(() => {
      selectedCell!.click();
    });
    expect(document.activeElement).toBe(container.querySelector('[data-blue-live-space-root]'));

    await act(async () => {
      window.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 't',
          ctrlKey: true,
          bubbles: true,
        }),
      );
    });
    await vi.waitFor(() => {
      expect(triggerSpy).toHaveBeenCalledWith({ mode: 'selected', liveObjectId: 'obj1' });
    });

    triggerSpy.mockClear();
    const tempoInput = container.querySelector('input[type="number"]') as HTMLInputElement;
    tempoInput.focus();
    act(() => {
      tempoInput.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 't',
          ctrlKey: true,
          bubbles: true,
        }),
      );
    });
    expect(triggerSpy).not.toHaveBeenCalled();
  });

  it('fences trigger work to the current Live session and the post-flush document revision', async () => {
    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    seedProject(makeBlueLiveSnapshot());
    const projectSession = useProjectStore.getState().sessionId;
    const revision = getProjectDocumentRevision() + 1;
    useProjectStore.setState({
      flushPendingPatches: vi.fn(async () => {
        acceptProjectDocumentRevision(projectSession, revision);
      }),
    });
    useBlueLiveStore.getState().setStatusFromSnapshot({
      running: true,
      status: 'running',
      sessionId: 44,
    });
    const trigger = vi.fn().mockResolvedValue({
      ok: true,
      status: 'submitted',
      targetCount: 2,
      noteCount: 2,
      documentRevision: revision,
      blueLiveSessionId: 44,
    });
    Object.assign(window, { blueAPI: { triggerBlueLiveObjects: trigger } });
    act(() =>
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      ),
    );
    const button = Array.from(container.querySelectorAll('button')).find(
      (candidate) => candidate.textContent === 'Trigger',
    )!;
    await act(async () => button.click());
    expect(trigger).toHaveBeenCalledWith(
      { mode: 'enabled' },
      { sessionId: 44, documentRevision: revision, inputEpoch: '1' },
    );
    useBlueLiveStore.getState().reset();
  });

  it('discards a pending Trigger when Power off retires its session during an edit flush', async () => {
    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    seedProject(makeBlueLiveSnapshot());
    const flush = Promise.withResolvers<void>();
    useProjectStore.setState({ flushPendingPatches: vi.fn(() => flush.promise) });
    useBlueLiveStore.getState().setStatusFromSnapshot({
      running: true,
      status: 'running',
      sessionId: 41,
    });
    const trigger = vi.fn();
    Object.assign(window, { blueAPI: { triggerBlueLiveObjects: trigger } });
    act(() =>
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      ),
    );
    const button = Array.from(container.querySelectorAll('button')).find(
      (candidate) => candidate.textContent === 'Trigger',
    )!;
    act(() => button.click());
    expect(button.disabled).toBe(true);
    act(() =>
      useBlueLiveStore.getState().setStatusFromSnapshot({
        running: false,
        status: 'stopped',
        sessionId: 41,
      }),
    );
    await act(async () => flush.resolve());
    expect(trigger).not.toHaveBeenCalled();
    expect(container.textContent).toContain('Turn on Project Audio');
    expect(useBlueLiveStore.getState().trigger.status).toBe('idle');
    useBlueLiveStore.getState().reset();
  });

  it('surfaces transient error feedback when the trigger fails', async () => {
    const triggerSpy = vi.fn().mockResolvedValue({
      ok: false,
      status: 'failed',
      code: 'engine-rejected',
      message: 'engine down',
      targetCount: 0,
      noteCount: 0,
      documentRevision: 0,
      blueLiveSessionId: 1,
    });
    (window as unknown as { blueAPI: unknown }).blueAPI = {
      triggerBlueLiveObjects: triggerSpy,
    };
    seedProject(makeBlueLiveSnapshot());
    useProjectStore.setState({
      flushPendingPatches: vi.fn().mockResolvedValue(undefined),
    } as unknown as Partial<ReturnType<typeof useProjectStore.getState>>);

    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    useBlueLiveStore.setState({ running: true, status: 'running' });

    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    const buttons = container.querySelectorAll('button');
    const triggerBtn = Array.from(buttons).find((b) => b.textContent === 'Trigger');
    await act(async () => {
      triggerBtn!.click();
    });
    await vi.waitFor(() => {
      expect(container.textContent).toContain('engine down');
    });
  });

  it('flashes triggered cells and the enabled trigger button', async () => {
    const triggerSpy = vi.fn().mockResolvedValue({
      ok: true,
      status: 'submitted',
      targetCount: 1,
      noteCount: 1,
      documentRevision: 0,
      blueLiveSessionId: 1,
    });
    (window as unknown as { blueAPI: unknown }).blueAPI = {
      triggerBlueLiveObjects: triggerSpy,
    };
    seedProject(makeBlueLiveSnapshot());
    useProjectStore.setState({
      flushPendingPatches: vi.fn().mockResolvedValue(undefined),
    } as unknown as Partial<ReturnType<typeof useProjectStore.getState>>);

    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    useBlueLiveStore.setState({ running: true, status: 'running' });

    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    const triggerBtn = Array.from(container.querySelectorAll('button')).find(
      (b) => b.textContent === 'Trigger',
    );
    expect(triggerBtn).toBeTruthy();

    const enabledCell = container.querySelector(
      '[data-blue-live-cell][data-column="0"][data-row="0"]',
    ) as HTMLElement;
    expect(enabledCell).toBeTruthy();
    expect(enabledCell.getAttribute('data-flashing')).toBeNull();

    await act(async () => {
      triggerBtn!.click();
    });

    await vi.waitFor(() => {
      expect(triggerSpy).toHaveBeenCalledWith({ mode: 'enabled' });
    });

    // Cell should be flashing
    expect(enabledCell.getAttribute('data-flashing')).toBe('true');
    expect(enabledCell.classList.contains('blue-live-cell--flashing')).toBe(true);
    const triggerLabel = triggerBtn!.querySelector('span');
    expect(triggerLabel?.classList.contains('blue-live-trigger-label--flashing')).toBe(true);
    expect(triggerBtn!.textContent).toBe('Trigger');

    // Toolbar should NOT display any "Submitted" or "✓" indicator text
    expect(container.textContent).not.toContain('Submitted');
    expect(container.textContent).not.toContain('✓');

    const firstFlashClass = triggerLabel?.className;
    await act(async () => {
      triggerBtn!.click();
    });
    expect(triggerSpy).toHaveBeenCalledTimes(2);
    expect(triggerLabel?.className).not.toBe(firstFlashClass);

    // After animation duration, cell flashing attribute should clear
    await vi.waitFor(
      () => {
        expect(enabledCell.getAttribute('data-flashing')).toBeNull();
        expect(triggerLabel?.classList.contains('blue-live-trigger-label--flashing')).toBe(false);
      },
      { timeout: 1000 },
    );
  });

  it('shows benign feedback when the enabled trigger has no targets', async () => {
    const triggerSpy = vi.fn().mockResolvedValue({
      ok: true,
      status: 'empty',
      targetCount: 0,
      noteCount: 0,
      documentRevision: 0,
      blueLiveSessionId: 1,
    });
    (window as unknown as { blueAPI: unknown }).blueAPI = {
      triggerBlueLiveObjects: triggerSpy,
    };
    seedProject(makeBlueLiveSnapshot());
    useProjectStore.setState({
      flushPendingPatches: vi.fn().mockResolvedValue(undefined),
    } as unknown as Partial<ReturnType<typeof useProjectStore.getState>>);

    const { useBlueLiveStore } = await import('../stores/blue-live-store');
    useBlueLiveStore.setState({ running: true, status: 'running' });

    act(() => {
      root.render(
        <HostDocumentContext.Provider value={document}>
          <LiveSpaceTab />
        </HostDocumentContext.Provider>,
      );
    });

    const triggerButton = Array.from(container.querySelectorAll('button')).find(
      (button) => button.textContent === 'Trigger',
    );
    await act(async () => {
      triggerButton?.click();
    });

    await vi.waitFor(() => {
      expect(container.textContent).toContain('No enabled cells to trigger');
    });
  });

  it('does not overwrite a newer cell edit when delayed lazy XML paste resolves', async () => {
    seedProject(makeBlueLiveSnapshot());
    const score = new GenericScore();
    score.setName('Stale Lazy Paste');
    const scoreXml = score.saveAsXML().toXml();

    let resolveRead!: (value: string | null) => void;
    const readScoreObjectXml = vi.fn().mockImplementation(
      () =>
        new Promise<string | null>((resolve) => {
          resolveRead = resolve;
        }),
    );
    const previousBlueApi = (window as unknown as { blueAPI?: unknown }).blueAPI;
    (window as unknown as { blueAPI: { readScoreObjectXml: typeof readScoreObjectXml } }).blueAPI =
      {
        readScoreObjectXml,
      };

    try {
      useScoreSelectionStore.getState().copySelected([
        {
          objectId: 'score-copy-delayed',
          objectType: 'GenericScore',
          name: 'Stale Lazy Paste',
          startBeats: 0,
          durationBeats: 2,
          backgroundColor: -1,
          isContainer: false,
          layerIndex: 0,
          groupId: 'score-root',
          editorTarget: {
            selectionId: 'score-copy-delayed',
            selectedObjectType: 'GenericScore',
            editorObjectType: 'GenericScore',
            ownerKind: 'timeline',
            displayContext: 'timeline',
            timeline: {
              rootGroupId: 'score-root',
              containerPath: [],
              layerId: 'layer-1',
            },
            supportsTimeBehavior: true,
            supportsRepeatPoint: true,
            supportsNoteProcessorChain: true,
          },
        },
      ]);

      act(() => {
        root.render(
          <HostDocumentContext.Provider value={document}>
            <LiveSpaceTab />
          </HostDocumentContext.Provider>,
        );
      });

      await openCellMenu(1, 0);
      await selectMenuItem('Paste');
      expect(readScoreObjectXml).toHaveBeenCalledTimes(1);

      const newerCell = {
        uniqueId: 'newer-cell-id',
        displayName: 'Newer Edit',
        enabled: true,
        keyTrigger: 0,
        midiTrigger: 0,
        soundObjectType: 'GenericScore',
        hasSoundObject: true,
        serializedXml: scoreXml,
      };
      act(() => {
        useProjectStore.getState().applyBlueLivePatch({
          type: 'setCell',
          column: 1,
          row: 0,
          cell: newerCell,
        });
      });

      await act(async () => {
        resolveRead(scoreXml);
        await Promise.resolve();
      });

      const current = useProjectStore.getState().blueLive!.bins.cells[1]![0];
      expect(current?.uniqueId).toBe('newer-cell-id');
      expect(current?.displayName).toBe('Newer Edit');
    } finally {
      (window as unknown as { blueAPI?: unknown }).blueAPI = previousBlueApi;
    }
  });

  it('rolls back optimistic blueLive.setCell when main rejects the patch with patchChanged false', async () => {
    const canonicalBlueLive = makeBlueLiveSnapshot();
    seedProject(canonicalBlueLive);

    const sessionId = useProjectStore.getState().sessionId;
    const initialRevision = getProjectDocumentRevision();
    const emptySnapshot = createEmptyProjectEditorSnapshot();
    const getProjectDocument = vi.fn().mockResolvedValue({
      title: 'BlueLive Test',
      author: 'Test',
      sampleRate: '44100',
      version: '2.10.0',
      filePath: '/test.blue',
      loaded: true,
      globalOrc: emptySnapshot.globalOrc,
      globalSco: emptySnapshot.globalSco,
      orchestra: { ...emptySnapshot.orchestra, loaded: true },
      projectProperties: emptySnapshot.projectProperties,
      transport: emptySnapshot.transport,
      blueLive: canonicalBlueLive,
    });
    const commitProjectDocumentPatches = vi.fn().mockResolvedValue({
      changed: false,
      revision: initialRevision,
      sessionId,
      patchChanged: [false],
    });
    const previousBlueApi = (window as unknown as { blueAPI?: unknown }).blueAPI;
    (
      window as unknown as {
        blueAPI: {
          commitProjectDocumentPatches: typeof commitProjectDocumentPatches;
          getProjectDocument: typeof getProjectDocument;
          acknowledgeHistoryBoundary: ReturnType<typeof vi.fn>;
          readProjectHistory: ReturnType<typeof vi.fn>;
        };
      }
    ).blueAPI = {
      commitProjectDocumentPatches,
      getProjectDocument,
      acknowledgeHistoryBoundary: vi.fn().mockResolvedValue(undefined),
      readProjectHistory: vi.fn().mockResolvedValue(null),
    };

    try {
      act(() => {
        useProjectStore.getState().applyBlueLivePatch({
          type: 'setCell',
          column: 0,
          row: 0,
          expectedLiveObjectId: 'obj1',
          cell: null,
        });
      });

      expect(useProjectStore.getState().blueLive!.bins.cells[0]![0]).toBeNull();

      await act(async () => {
        __testFlushPendingPatches();
        await __testAwaitPendingPatches();
      });

      expect(commitProjectDocumentPatches).toHaveBeenCalledTimes(1);
      expect(getProjectDocument).toHaveBeenCalledTimes(1);
      expect(useProjectStore.getState().blueLive!.bins.cells[0]![0]?.uniqueId).toBe('obj1');
    } finally {
      __testClearPendingPatches();
      (window as unknown as { blueAPI?: unknown }).blueAPI = previousBlueApi;
    }
  });

  it('uses the current projectRevision when delayed lazy XML copy resolves after another edit', async () => {
    const lazyBlueLive = makeBlueLiveSnapshot();
    lazyBlueLive.bins.cells[0]![0] = {
      ...lazyBlueLive.bins.cells[0]![0]!,
      serializedXml: undefined,
    };
    seedProject(lazyBlueLive);

    const score = new GenericScore();
    score.setName('OSC1');
    const scoreXml = score.saveAsXML().toXml();

    let resolveRead!: (value: string | null) => void;
    const readScoreObjectXml = vi.fn().mockImplementation(
      () =>
        new Promise<string | null>((resolve) => {
          resolveRead = resolve;
        }),
    );
    const previousBlueApi = (window as unknown as { blueAPI?: unknown }).blueAPI;
    (window as unknown as { blueAPI: { readScoreObjectXml: typeof readScoreObjectXml } }).blueAPI =
      {
        readScoreObjectXml,
      };

    try {
      act(() => {
        root.render(
          <HostDocumentContext.Provider value={document}>
            <LiveSpaceTab />
          </HostDocumentContext.Provider>,
        );
      });

      const initialRevision = getProjectDocumentRevision();
      const updatedRevision = initialRevision + 5;

      await openCellMenu(0, 0);
      await selectMenuItem('Copy');
      expect(readScoreObjectXml).toHaveBeenCalledTimes(1);

      act(() => {
        acceptProjectDocumentRevision(useProjectStore.getState().sessionId, updatedRevision);
      });

      await act(async () => {
        resolveRead(scoreXml);
        await Promise.resolve();
        await Promise.resolve();
      });

      expect(captureBlueLiveSoundObject).toHaveBeenCalledWith({
        projectSessionId: useProjectStore.getState().sessionId,
        projectRevision: updatedRevision,
        liveObjectId: 'obj1',
      });
      expect(useScoreSelectionStore.getState().clipboard).toEqual([
        expect.objectContaining({
          objectId: 'obj1',
          serializedXml: scoreXml,
        }),
      ]);
    } finally {
      (window as unknown as { blueAPI?: unknown }).blueAPI = previousBlueApi;
    }
  });

  it('aborts delayed lazy XML paste into an empty cell when grid structure changes', async () => {
    const blueLive = makeBlueLiveSnapshot();
    blueLive.bins.cells[1] = [null, null];
    seedProject(blueLive);

    const score = new GenericScore();
    score.setName('Stale Empty Paste');
    const scoreXml = score.saveAsXML().toXml();

    let resolveRead!: (value: string | null) => void;
    const readScoreObjectXml = vi.fn().mockImplementation(
      () =>
        new Promise<string | null>((resolve) => {
          resolveRead = resolve;
        }),
    );
    const previousBlueApi = (window as unknown as { blueAPI?: unknown }).blueAPI;
    (window as unknown as { blueAPI: { readScoreObjectXml: typeof readScoreObjectXml } }).blueAPI =
      {
        readScoreObjectXml,
      };

    try {
      useScoreSelectionStore.getState().copySelected([
        {
          objectId: 'score-copy-empty-resize',
          objectType: 'GenericScore',
          name: 'Stale Empty Paste',
          startBeats: 0,
          durationBeats: 2,
          backgroundColor: -1,
          isContainer: false,
          layerIndex: 0,
          groupId: 'score-root',
          editorTarget: {
            selectionId: 'score-copy-empty-resize',
            selectedObjectType: 'GenericScore',
            editorObjectType: 'GenericScore',
            ownerKind: 'timeline',
            displayContext: 'timeline',
            timeline: {
              rootGroupId: 'score-root',
              containerPath: [],
              layerId: 'layer-1',
            },
            supportsTimeBehavior: true,
            supportsRepeatPoint: true,
            supportsNoteProcessorChain: true,
          },
        },
      ]);

      act(() => {
        root.render(
          <HostDocumentContext.Provider value={document}>
            <LiveSpaceTab />
          </HostDocumentContext.Provider>,
        );
      });

      await openCellMenu(1, 0);
      await selectMenuItem('Paste');
      expect(readScoreObjectXml).toHaveBeenCalledTimes(1);

      act(() => {
        useProjectStore.getState().applyBlueLivePatch({
          type: 'removeRow',
          index: 0,
        });
      });

      await act(async () => {
        resolveRead(scoreXml);
        await Promise.resolve();
        await Promise.resolve();
      });

      expect(useProjectStore.getState().blueLive!.bins.rows).toBe(1);
      expect(useProjectStore.getState().blueLive!.bins.cells[1]![0]).toBeNull();
    } finally {
      __testClearPendingPatches();
      (window as unknown as { blueAPI?: unknown }).blueAPI = previousBlueApi;
    }
  });
});
