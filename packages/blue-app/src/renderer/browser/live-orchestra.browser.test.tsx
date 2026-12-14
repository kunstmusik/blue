import {
  BlueData,
  BlueSynthBuilder,
  BlueX7,
  GenericInstrument,
  JavaScriptInstrument,
  PythonInstrument,
  type Instrument,
} from '@blue/data';
import { EditorView } from '@codemirror/view';
import { act } from 'react';
import { toast, Toaster } from 'sonner';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { commands, page } from 'vite-plus/test/browser';
import type {
  LiveOrchestraApplyRequest,
  LiveOrchestraApplyResult,
  LiveOrchestraStatusSnapshot,
} from '../../shared/live-orchestra';
import {
  applyProjectDocumentPatch,
  createEmptyProjectEditorSnapshot,
  createProjectEditorSnapshot,
  type GenericInstrumentSnapshot,
} from '../../shared/project-editor';
import OrchestraPanel from '../components/workbench/panels/OrchestraPanel';
import SelectedCodeEditor from '../components/workbench/panels/editors/SelectedCodeEditor';
import InstrumentEditorPanel from '../components/workbench/panels/orchestra/InstrumentEditorPanel';
import { HostDocumentContext } from '../hooks/use-host-document';
import { executeProjectCommand } from '../lib/history-scope-router';
import { useProjectStore } from '../stores/project-store';
import { useOutputStore } from '../stores/output-store';
import { useWorkbenchStore } from '../stores/workbench-store';
import { PROJECT_MESSAGES_TAB } from '../../shared/xml-diagnostics';
import '../styles/index.css';

const owner = { kind: 'arrangement', key: '10' } as const;
const instrument: GenericInstrumentSnapshot = {
  assignmentId: '1',
  type: 'generic',
  name: 'Lead',
  enabled: true,
  comment: '',
  text: 'aTone oscili 0.1, 440',
  globalOrc: '',
  globalSco: '',
  udolist: [],
};

function snapshot(
  version = 2,
  state: 'current' | 'edited' | 'preparing' = 'edited',
): LiveOrchestraStatusSnapshot {
  return {
    documentId: 'orchestra-project',
    generation: '5',
    sequence: String(version),
    owners: [
      {
        owner,
        publicId: '1',
        authored: { version: String(version), label: `Version ${version}` },
        accepted: { version: '1', label: 'Version 1' },
        pendingCorrelation: state === 'preparing' ? 'pending-1' : null,
        activity: true,
        state,
      },
    ],
  };
}

function editorFrom(container: HTMLElement, label: string): EditorView {
  const element = container.querySelector<HTMLElement>(
    `[data-editor-kind][aria-label="${label}"] .cm-editor`,
  );
  const editor = element && EditorView.findFromDOM(element);
  expect(editor).toBeTruthy();
  return editor!;
}

function pressEnter(target: HTMLElement, shiftKey: boolean, repeat = false): KeyboardEvent {
  const host = target.ownerDocument.defaultView!;
  const mac = /Mac|iPhone|iPad|iPod/.test(host.navigator.platform);
  const event = new KeyboardEvent('keydown', {
    key: 'Enter',
    code: 'Enter',
    ctrlKey: !mac,
    metaKey: mac,
    shiftKey,
    bubbles: true,
    cancelable: true,
    repeat,
  });
  target.dispatchEvent(event);
  return event;
}

describe('project Apply to Audio', () => {
  const roots: Root[] = [];
  const containers: HTMLElement[] = [];
  let popout: Window | null = null;
  let priorApi: Window['blueAPI'];
  let priorState: ReturnType<typeof useProjectStore.getState>;
  let canonical: LiveOrchestraStatusSnapshot;
  let apply: ReturnType<typeof vi.fn>;
  let flush: ReturnType<typeof vi.fn>;
  let patch: ReturnType<typeof vi.fn>;
  let publish: ((value: LiveOrchestraStatusSnapshot | null) => void) | undefined;
  let unsubscribe: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    priorApi = window.blueAPI;
    priorState = useProjectStore.getState();
    canonical = snapshot();
    apply = vi.fn(async (request: LiveOrchestraApplyRequest) => ({
      status: 'accepted' as const,
      correlation: request.correlation,
    }));
    flush = vi.fn(async () => {});
    patch = vi.fn(async () => {});
    unsubscribe = vi.fn();
    publish = undefined;
    window.blueAPI = {
      ...priorApi,
      getLiveOrchestraStatus: async () => canonical,
      onLiveOrchestraStatus: (listener) => {
        publish = listener;
        return unsubscribe;
      },
      applyLiveOrchestra: apply,
    };
    const empty = createEmptyProjectEditorSnapshot();
    useProjectStore.getState().setProjectInfo({
      ...empty,
      loaded: true,
      sessionId: 7,
      documentId: canonical.documentId,
      orchestra: {
        ...empty.orchestra,
        loaded: true,
        arrangement: {
          rows: [
            {
              assignmentId: '1',
              liveOrchestraOwnerKey: owner.key,
              enabled: true,
              instrumentName: instrument.name,
              instrumentType: 'generic',
              editable: true,
            },
          ],
        },
        instruments: [instrument],
      },
    });
    useProjectStore.setState({ updateOrchestra: patch, flushPendingPatches: flush });
  });

  afterEach(async () => {
    await act(async () => {
      for (const root of roots.splice(0)) root.unmount();
    });
    for (const container of containers.splice(0)) container.remove();
    toast.dismiss();
    popout?.close();
    popout = null;
    useProjectStore.setState(priorState, true);
    window.blueAPI = priorApi;
  });

  async function renderIn(node: React.ReactNode, doc = document): Promise<HTMLElement> {
    const container = doc.createElement('div');
    container.style.cssText = 'height: 540px; width: 820px';
    doc.body.appendChild(container);
    containers.push(container);
    const root = createRoot(container);
    roots.push(root);
    await act(async () =>
      root.render(
        <HostDocumentContext.Provider value={doc}>
          {node}
          {doc === document && <Toaster />}
        </HostDocumentContext.Provider>,
      ),
    );
    return container;
  }

  function selectProjectInstrument(
    source: Instrument,
  ): LiveOrchestraStatusSnapshot['owners'][number] {
    const project = new BlueData();
    project.getArrangement().addInstrument(source, '1');
    const editorSnapshot = createProjectEditorSnapshot(project, null, 7, canonical.documentId);
    useProjectStore.getState().setProjectInfo(editorSnapshot);
    const key = editorSnapshot.orchestra.arrangement.rows[0]!.liveOrchestraOwnerKey!;
    const status = {
      ...canonical.owners[0]!,
      owner: { kind: 'arrangement' as const, key },
    };
    canonical = { ...canonical, owners: [status] };
    return status;
  }

  it('preserves selection on renumber and restores blank and conflicting fields', async () => {
    const current = useProjectStore.getState().orchestra;
    const second = {
      ...current.arrangement.rows[0]!,
      assignmentId: '2',
      liveOrchestraOwnerKey: '20',
    };
    const show = (id: string) =>
      useProjectStore.setState({
        orchestra: {
          ...current,
          arrangement: { rows: [current.arrangement.rows[0]!, { ...second, assignmentId: id }] },
          instruments: [instrument, { ...instrument, assignmentId: id, name: 'Bass' }],
        },
      });
    show('2');
    const container = await renderIn(<OrchestraPanel />);
    const field = () =>
      container.querySelectorAll<HTMLInputElement>('[aria-label="Instrument ID"]')[1]!;
    await act(async () => (field().closest('[data-assignment-id]') as HTMLElement).click());
    const edit = async (id: string) =>
      act(async () => {
        const input = field();
        input.focus();
        input.value = id;
        input.blur();
      });
    for (const invalid of ['  ', ' 1 ']) {
      await edit(invalid);
      expect(field().value).toBe('2');
      expect(patch).not.toHaveBeenCalled();
    }
    await edit(' 4 ');
    expect(patch).toHaveBeenCalledWith({
      type: 'updateAssignment',
      assignmentId: '2',
      nextAssignmentId: '4',
    });
    for (const id of ['4', '2', '4']) {
      await act(async () => show(id));
      await vi.waitFor(() =>
        expect(editorFrom(container, 'Bass Instrument code editor')).toBeTruthy(),
      );
    }
  });

  it('refuses a newer canonical body committed in a different window during flush', async () => {
    await renderIn(<OrchestraPanel />);
    const button = page.getByRole('button', { name: 'Apply to Audio', exact: true });
    await expect.element(button).toBeEnabled();
    flush.mockImplementationOnce(async () => {
      canonical = {
        ...snapshot(3),
        owners: [{ ...snapshot(3).owners[0]!, authoredDigest: '0'.repeat(64) }],
      };
    });
    await act(async () => (button.element() as HTMLButtonElement).click());
    await vi.waitFor(() => expect(document.body.textContent).toContain('instrument changed'));
    expect(apply).not.toHaveBeenCalled();
  });

  it('exposes authored and accepted status without adding an editor row', async () => {
    await renderIn(<OrchestraPanel />);
    const button = page.getByRole('button', { name: 'Apply to Audio', exact: true });
    await expect
      .element(button)
      .toHaveAttribute('aria-description', 'Edited · Project Version 2 · New notes Version 1');
    await act(async () => (button.element() as HTMLButtonElement).focus());
    await vi.waitFor(() =>
      expect(document.querySelector('[role="tooltip"]')?.textContent).toContain('Version 1'),
    );
    await act(async () => publish?.(snapshot(3, 'preparing')));
    await expect
      .element(button)
      .toHaveAttribute(
        'aria-description',
        'Preparing · Project Version 3 · New notes Version 1. Preparing the instrument for audio…',
      );
  });

  it('settles the composing body, awaits the workbench patch, and submits the final committed version once', async () => {
    const container = await renderIn(<OrchestraPanel />);
    const button = page.getByRole('button', { name: 'Apply to Audio', exact: true });
    await expect.element(button).toBeEnabled();
    const editor = editorFrom(container, 'Lead Instrument code editor');
    const last = editor.state.doc.length;
    await act(async () => {
      editor.focus();
      editor.contentDOM.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
      editor.dispatch({ changes: { from: last, insert: '1' }, userEvent: 'input.type.compose' });
    });
    expect(patch).not.toHaveBeenCalled();
    expect(apply).not.toHaveBeenCalled();

    flush.mockImplementation(async () => {
      canonical = snapshot(3);
      expect(patch).toHaveBeenCalledWith(
        { type: 'updateInstrument', assignmentId: '1', patch: { text: instrument.text + '1' } },
        expect.objectContaining({ phase: 'single' }),
      );
    });
    await act(async () => {
      const element = button.element() as HTMLButtonElement;
      element.click();
      element.click();
    });
    expect(apply).not.toHaveBeenCalled();
    await act(async () => {
      editor.contentDOM.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }));
    });
    await vi.waitFor(() => expect(apply).toHaveBeenCalledTimes(1));
    expect(apply).toHaveBeenCalledWith({
      documentId: 'orchestra-project',
      generation: '5',
      expectedVersion: '3',
      owner,
      correlation: expect.any(String),
    });
    await act(async () => publish?.(snapshot(4, 'preparing')));
    await expect.element(button).toBeDisabled();
  });

  it('runs only the focused shortcut and refuses to submit when flushing failed', async () => {
    const container = await renderIn(<OrchestraPanel />);
    const button = page.getByRole('button', { name: 'Apply to Audio', exact: true });
    await expect.element(button).toBeEnabled();
    const body = editorFrom(container, 'Lead Instrument code editor');
    const outsideEditor = container.querySelector<HTMLButtonElement>('button')!;
    await act(async () => {
      outsideEditor.focus();
      pressEnter(outsideEditor, true);
      body.focus();
      body.contentDOM.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'Enter',
          code: 'Enter',
          bubbles: true,
          cancelable: true,
        }),
      );
      expect(body.state.doc.lines).toBe(2);
      pressEnter(body.contentDOM, false);
      pressEnter(body.contentDOM, true, true);
    });
    expect(flush).not.toHaveBeenCalled();
    expect(apply).not.toHaveBeenCalled();

    flush.mockRejectedValueOnce(new Error('Document patch was rejected.'));
    await act(async () => {
      expect(pressEnter(body.contentDOM, true).defaultPrevented).toBe(true);
    });
    await expect.element(page.getByText('Could not apply instrument 1')).toBeVisible();
    expect(flush).toHaveBeenCalledTimes(1);
    expect(apply).not.toHaveBeenCalled();

    const save = vi.fn(async () => {});
    await executeProjectCommand(save, container.ownerDocument);
    expect(save).toHaveBeenCalledTimes(1);
    expect(apply).not.toHaveBeenCalled();
  });

  it('discards old status and applies across a tab change while flushing', async () => {
    const originalRead = window.blueAPI.getLiveOrchestraStatus;
    let resolveRead: ((status: LiveOrchestraStatusSnapshot) => void) | undefined;
    window.blueAPI.getLiveOrchestraStatus = vi.fn(
      () =>
        new Promise((resolve) => {
          resolveRead = resolve;
        }),
    );
    await renderIn(<OrchestraPanel />);
    await act(async () => {
      publish?.(snapshot(3));
      resolveRead?.({ ...snapshot(2), owners: [] });
    });
    window.blueAPI.getLiveOrchestraStatus = originalRead;
    canonical = snapshot(3);

    const first = Promise.withResolvers<void>();
    flush.mockReturnValueOnce(first.promise);
    const button = page.getByRole('button', { name: 'Apply to Audio', exact: true });
    await expect.element(button).toBeEnabled();
    await button.click();
    await vi.waitFor(() => expect(flush).toHaveBeenCalledOnce());
    await page.getByRole('button', { name: 'Comments', exact: true }).click();
    await act(async () => first.resolve());
    expect(apply).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ expectedVersion: '3' }),
    );

    const second = Promise.withResolvers<void>();
    flush.mockReturnValueOnce(second.promise);
    await button.click();
    await vi.waitFor(() => expect(flush).toHaveBeenCalledTimes(2));
    await act(async () => publish?.(null));
    await act(async () => second.resolve());
    expect(apply).toHaveBeenCalledOnce();
  });

  it('shows one toast for a failed compile and links to its Output details', async () => {
    await renderIn(<OrchestraPanel />);
    const outputState = useOutputStore.getState();
    const openPanel = vi
      .spyOn(useWorkbenchStore.getState(), 'openPanel')
      .mockImplementation(() => {});
    try {
      useOutputStore.setState({ tabs: {}, tabOrder: [], activeTabId: null });
      useOutputStore.getState().appendToTab('Csound', 'Csound parser error\n', 'stderr');
      const button = page.getByRole('button', { name: 'Apply to Audio', exact: true });
      await button.click();
      await vi.waitFor(() => expect(apply).toHaveBeenCalledOnce());
      const correlation = apply.mock.calls[0]![0].correlation;
      const current = canonical.owners[0]!;
      const rejected = {
        ...current,
        state: 'failed',
        reason: { code: 'compile-failure', message: 'Fix the instrument body and retry.' },
        outputReference: PROJECT_MESSAGES_TAB,
      } as const;
      await act(async () =>
        publish?.({
          ...canonical,
          sequence: '3',
          owners: [{ ...current, state: 'preparing', pendingCorrelation: correlation }],
        }),
      );
      await act(async () => publish?.({ ...canonical, sequence: '4', owners: [rejected] }));
      await act(async () => publish?.({ ...canonical, sequence: '5', owners: [rejected] }));
      await expect.element(page.getByText('Could not apply instrument 1')).toBeVisible();
      await expect
        .element(page.getByText('Csound could not compile this instrument.'))
        .toBeVisible();
      expect(document.querySelectorAll('[data-sonner-toast]')).toHaveLength(1);
      expect(document.body.innerText).not.toContain('Fix the instrument body and retry.');
      await page.getByRole('button', { name: 'Show Output', exact: true }).click();
      expect(openPanel).toHaveBeenCalledWith('OutputTopComponent');
      expect(useOutputStore.getState().activeTabId).toBe('Csound');
      const tab = useOutputStore.getState().tabs[PROJECT_MESSAGES_TAB];
      expect(
        tab?.lines.filter((line) => line.text === 'Fix the instrument body and retry.'),
      ).toHaveLength(1);
    } finally {
      openPanel.mockRestore();
      useOutputStore.setState(outputState, true);
    }
  });

  it('reports a note initialization failure after accepting its Apply', async () => {
    await renderIn(<OrchestraPanel />);
    const button = page.getByRole('button', { name: 'Apply to Audio', exact: true });
    await button.click();
    await vi.waitFor(() => expect(apply).toHaveBeenCalledOnce());
    const before = canonical.owners[0]!;
    const current = { ...before, state: 'current', accepted: before.authored } as const;
    await act(async () => publish?.({ ...canonical, sequence: '3', owners: [current] }));
    expect(document.querySelectorAll('[data-sonner-toast]')).toHaveLength(0);
    const failed = {
      ...before,
      state: 'failed',
      reason: {
        code: 'preparation-failure',
        message:
          'A new note could not initialize. Project audio restored the previous instrument definition.',
      },
    } as const;
    await act(async () => publish?.({ ...canonical, sequence: '4', owners: [failed] }));
    await act(async () => publish?.({ ...canonical, sequence: '5', owners: [failed] }));
    await expect.element(page.getByText('Could not apply instrument 1')).toBeVisible();
    expect(document.querySelectorAll('[data-sonner-toast]')).toHaveLength(1);
  });

  it('keeps Apply discoverable in the header with a shortcut tooltip and no instructions', async () => {
    window.blueAPI.getLiveOrchestraStatus = async () => null;
    const container = await renderIn(<OrchestraPanel />);
    const button = page.getByRole('button', { name: 'Apply to Audio', exact: true });
    await expect.element(button).toHaveAttribute('aria-disabled', 'true');
    const control = button.element() as HTMLButtonElement;
    const tabs = page
      .getByRole('button', { name: 'Comments', exact: true })
      .element().parentElement;
    expect(control.parentElement).toBe(tabs);
    const bounds = control.getBoundingClientRect();
    const tabBounds = tabs!.getBoundingClientRect();
    expect(tabBounds.right - bounds.right).toBeLessThan(20);
    expect(bounds.top).toBeGreaterThanOrEqual(tabBounds.top);
    expect(bounds.bottom).toBeLessThanOrEqual(tabBounds.bottom);
    await act(async () => control.focus());
    expect(document.activeElement).toBe(control);
    await vi.waitFor(() =>
      expect(document.querySelector('[role="tooltip"]')?.textContent).toMatch(
        /(Cmd|Ctrl)\+Shift\+Enter/,
      ),
    );
    control.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true }),
    );
    await vi.waitFor(() => expect(document.querySelector('[role="tooltip"]')).toBeNull());

    const editor = editorFrom(container, 'Lead Instrument code editor');
    await act(async () => {
      control.click();
      editor.focus();
      expect(pressEnter(editor.contentDOM, true).defaultPrevented).toBe(true);
    });
    expect(apply).not.toHaveBeenCalled();
    expect(flush).not.toHaveBeenCalled();
    expect(editor.state.doc.toString()).toBe(instrument.text);

    const supported = snapshot(3);
    await act(async () => publish?.(supported));
    await expect.element(button).toBeEnabled();
    await act(async () => {
      publish?.(null);
      publish?.(supported);
    });
    await expect.element(button).toHaveAttribute('aria-disabled', 'true');
    await act(async () => publish?.({ ...supported, sequence: '4', owners: [] }));
    await expect.element(button).toHaveAttribute('aria-disabled', 'true');
    await act(async () =>
      publish?.({
        ...supported,
        sequence: '5',
        owners: [
          {
            ...supported.owners[0]!,
            state: 'reopen-audio',
            reason: { code: 'unsupported-ksmps', message: 'Live revision needs ksmps = 1.' },
          },
        ],
      }),
    );
    await expect.element(button).toHaveAttribute('aria-disabled', 'true');
    expect(container.innerText).not.toMatch(
      /reopen audio|availability could not|Live revision needs/i,
    );
    await act(async () => control.focus());
    await vi.waitFor(() =>
      expect(document.querySelector('[role="tooltip"]')?.textContent).toContain(
        'Live revision needs ksmps = 1.',
      ),
    );
  });

  it.each(['Generic', 'BSB'])('applies from the embedded %s UDO tab', async (kind) => {
    if (kind === 'BSB') {
      const synth = new BlueSynthBuilder();
      synth.setName('Synth');
      synth.setInstrumentText('aTone oscili 0.1, 440');
      selectProjectInstrument(synth);
    }
    const container = await renderIn(<OrchestraPanel />);
    await page.getByRole('button', { name: 'UDO', exact: true }).click();
    const add = container.querySelector<HTMLButtonElement>('[title="Add UDO"]')!;
    await act(async () => {
      add.focus();
      expect(pressEnter(add, true).defaultPrevented).toBe(true);
    });
    await vi.waitFor(() => expect(apply).toHaveBeenCalledOnce());
    expect(patch).not.toHaveBeenCalled();
  });

  it('applies the selected instrument from Comments and Global Orc', async () => {
    const container = await renderIn(<OrchestraPanel />);
    const button = page.getByRole('button', { name: 'Apply to Audio', exact: true });
    await page.getByRole('button', { name: 'Comments', exact: true }).click();
    await expect.element(button).toBeEnabled();
    const comments = container.querySelector('textarea')!;
    await act(async () => {
      comments.focus();
      expect(pressEnter(comments, true).defaultPrevented).toBe(true);
    });
    await vi.waitFor(() => expect(apply).toHaveBeenCalledOnce());
    await page.getByRole('button', { name: 'Instrument Editor', exact: true }).click();
    await page.getByRole('button', { name: 'Global Orc', exact: true }).click();
    await expect.element(button).toBeEnabled();
    const global = editorFrom(container, 'Lead Global Orc code editor');
    await act(async () => {
      global.focus();
      expect(pressEnter(global.contentDOM, true).defaultPrevented).toBe(true);
    });
    await vi.waitFor(() => expect(apply).toHaveBeenCalledTimes(2));
    expect(apply).toHaveBeenLastCalledWith(
      expect.objectContaining({ owner, expectedVersion: '2' }),
    );
    expect(patch).not.toHaveBeenCalled();
  });

  it('applies the selected BlueSynthBuilder body from Code and Interface', async () => {
    const synth = new BlueSynthBuilder();
    synth.setName('Synth');
    synth.setInstrumentText('aTone oscili 0.1, 440');
    const status = selectProjectInstrument(synth);
    const container = await renderIn(<OrchestraPanel />);
    const applyButton = page.getByRole('button', { name: 'Apply to Audio', exact: true });
    await expect.element(applyButton).toBeEnabled();
    expect(applyButton.element().parentElement).toBe(
      page.getByRole('button', { name: 'Comments', exact: true }).element().parentElement,
    );
    await page.getByRole('button', { name: 'Code', exact: true }).click();
    const editor = editorFrom(container, 'Synth Instrument code editor');
    const body = 'aTone oscili 0.2, 330';
    flush.mockImplementationOnce(async () => {
      expect(patch).toHaveBeenCalledWith(
        { type: 'updateInstrument', assignmentId: '1', patch: { instrumentText: body } },
        expect.objectContaining({ phase: 'single' }),
      );
      canonical = {
        ...canonical,
        sequence: '3',
        owners: [{ ...status, authored: { version: '3', label: 'Version 3' } }],
      };
    });
    await act(async () => {
      editor.focus();
      editor.dispatch({
        changes: { from: 0, to: editor.state.doc.length, insert: body },
        userEvent: 'input.type',
      });
      expect(pressEnter(editor.contentDOM, true).defaultPrevented).toBe(true);
    });
    await vi.waitFor(() =>
      expect(apply).toHaveBeenCalledWith(
        expect.objectContaining({ owner: status.owner, expectedVersion: '3' }),
      ),
    );
    await page.getByRole('button', { name: 'Interface', exact: true }).click();
    await applyButton.click();
    await vi.waitFor(() => expect(apply).toHaveBeenCalledTimes(2));
    expect(apply).toHaveBeenLastCalledWith(
      expect.objectContaining({ owner: status.owner, expectedVersion: '3' }),
    );
  });

  it.each([
    ['Python Instrument', () => new PythonInstrument()],
    ['JavaScript Instrument', () => new JavaScriptInstrument()],
    ['BlueX7', () => new BlueX7()],
  ] as const)('shows the engine reason for the unavailable %s action', async (_, create) => {
    const status = selectProjectInstrument(create());
    const message = 'This instrument uses a fixed definition.';
    canonical = {
      ...canonical,
      owners: [{ ...status, state: 'reopen-audio', reason: { code: 'unsupported', message } }],
    };
    await renderIn(<OrchestraPanel />);
    const button = page.getByRole('button', { name: 'Apply to Audio', exact: true });
    await expect.element(button).toBeDisabled();
    const control = button.element() as HTMLButtonElement;
    const tabs = page
      .getByRole('button', { name: 'Comments', exact: true })
      .element().parentElement;
    expect(control.parentElement).toBe(tabs);
    await act(async () => control.focus());
    await vi.waitFor(() =>
      expect(document.querySelector('[role="tooltip"]')?.textContent).toContain(message),
    );
    await act(async () => control.click());
    expect(flush).not.toHaveBeenCalled();
    expect(apply).not.toHaveBeenCalled();
  });

  it('targets the confirmed owner of a new Generic Instrument without reopening the project', async () => {
    const project = new BlueData();
    const lead = new GenericInstrument();
    lead.setName('Lead');
    lead.setText(instrument.text);
    project.getArrangement().addInstrument(lead, '1');
    const readCanonical = () => createProjectEditorSnapshot(project, null, 7, canonical.documentId);
    let revision = 0;
    window.blueAPI.getProjectDocument = async () => readCanonical();
    window.blueAPI.commitProjectDocumentPatches = async (patches) => {
      for (const submitted of patches) applyProjectDocumentPatch(project, submitted);
      // The originating workbench receives a receipt without an updated snapshot.
      return { sessionId: 7, revision: ++revision, changed: true };
    };
    useProjectStore.getState().setProjectInfo(readCanonical());
    useProjectStore.setState({
      updateOrchestra: priorState.updateOrchestra,
      flushPendingPatches: priorState.flushPendingPatches,
    });
    const container = await renderIn(<OrchestraPanel />);
    await page.getByRole('button', { name: '+ Add', exact: true }).click();
    await page.getByRole('button', { name: 'Generic Instrument', exact: true }).click();
    await act(async () => useProjectStore.getState().flushPendingPatches());
    const row = container.querySelector<HTMLElement>('[data-assignment-id="2"]')!;
    expect(row).toBeTruthy();
    await act(async () => row.click());

    const name = project.getArrangement().getInstrumentById('2')!.getName() || 'Generic Instrument';
    const bodyEditor = editorFrom(container, `${name} Instrument code editor`);
    const body = 'aTone oscili 0.1, 440\nout aTone';
    await act(async () => {
      bodyEditor.dispatch({
        changes: { from: 0, to: bodyEditor.state.doc.length, insert: body },
        userEvent: 'input.paste',
      });
      await useProjectStore.getState().flushPendingPatches();
    });
    expect((readCanonical().orchestra.instruments[1] as GenericInstrumentSnapshot).text).toBe(body);

    const newOwner = {
      kind: 'arrangement' as const,
      key: readCanonical().orchestra.arrangement.rows[1]!.liveOrchestraOwnerKey!,
    };
    const supported = snapshot(3);
    canonical = {
      ...supported,
      owners: [{ ...supported.owners[0]!, owner: newOwner, publicId: '2' }],
    };
    await act(async () => publish?.(canonical));
    const applyButton = page.getByRole('button', { name: 'Apply to Audio', exact: true });
    await expect.element(applyButton).toBeEnabled();
    await applyButton.click();
    await vi.waitFor(() =>
      expect(apply).toHaveBeenCalledWith(
        expect.objectContaining({
          owner: newOwner,
          expectedVersion: '3',
        }),
      ),
    );
  });

  it('adopts an existing editor and accepts the registration replay only until audio resets', async () => {
    const container = await renderIn(<OrchestraPanel />);
    const button = () =>
      container.querySelector('[aria-label="Apply to Audio"]')?.getAttribute('aria-disabled');
    await vi.waitFor(() => expect(button()).toBe('false'));
    const editor = editorFrom(container, 'Lead Instrument code editor');
    popout = window.open('about:blank', 'adopt-orchestra', 'popup,width=850,height=700');
    expect(popout).toBeTruthy();
    popout!.blueAPI = { ...window.blueAPI, getLiveOrchestraStatus: async () => null };
    const host = popout!.document;
    host.body.appendChild(container);
    await act(async () =>
      roots[0]!.render(
        <HostDocumentContext.Provider value={host}>
          <OrchestraPanel />
        </HostDocumentContext.Provider>,
      ),
    );
    await vi.waitFor(() => expect(button()).toBe('true'));
    expect(editorFrom(container, 'Lead Instrument code editor')).toBe(editor);
    expect(editor.root).toBe(host);
    await act(async () => publish?.(canonical));
    expect(button()).toBe('false');
    await act(async () => {
      publish?.(null);
      publish?.(canonical);
    });
    expect(button()).toBe('true');
    await act(async () => publish?.(snapshot(3)));
    expect(button()).toBe('false');
  });

  it('uses the detached editor scope and leaves the Library and Blue Live evaluation in their existing paths', async () => {
    const synth = new BlueSynthBuilder();
    synth.setName('Detached Synth');
    synth.setInstrumentText('aTone oscili 0.1, 440');
    selectProjectInstrument(synth);
    popout = window.open('about:blank', 'live-orchestra-popout', 'popup,width=850,height=700');
    expect(popout).toBeTruthy();
    const applyDetached = vi.fn<
      (request: LiveOrchestraApplyRequest) => Promise<LiveOrchestraApplyResult>
    >(async (request) => ({ status: 'accepted', correlation: request.correlation }));
    let detachedReady = false;
    popout!.blueAPI = {
      ...window.blueAPI,
      getLiveOrchestraStatus: async () => (detachedReady ? canonical : null),
      applyLiveOrchestra: applyDetached,
    };
    for (const stylesheet of document.head.querySelectorAll('style, link[rel="stylesheet"]'))
      popout!.document.head.appendChild(stylesheet.cloneNode(true));
    const detached = await renderIn(<OrchestraPanel />, popout!.document);
    const detachedButton = () => detached.querySelector('[aria-keyshortcuts$="+Enter"]');
    await vi.waitFor(() => expect(detachedButton()?.getAttribute('aria-disabled')).toBe('true'));
    detachedReady = true;
    await act(async () => publish?.(canonical));
    await vi.waitFor(() => expect(detachedButton()?.getAttribute('aria-disabled')).toBe('false'));
    await act(async () => (detachedButton() as HTMLButtonElement).focus());
    await vi.waitFor(() =>
      expect(popout!.document.querySelector('[role="tooltip"]')?.textContent).toMatch(
        /Shift\+Enter/,
      ),
    );
    expect(document.querySelector('[role="tooltip"]')).toBeNull();
    await commands.pressPopoutKey('live-orchestra-popout', 'Escape');
    await vi.waitFor(() => expect(popout!.document.querySelector('[role="tooltip"]')).toBeNull());
    const codeTab = detached.querySelector<HTMLButtonElement>('[data-bsb-editor-tab="code"]')!;
    await act(async () => codeTab.click());
    const body = editorFrom(detached, 'Detached Synth Instrument code editor');
    await act(async () => {
      body.focus();
      pressEnter(body.contentDOM, true);
    });
    await vi.waitFor(() => expect(applyDetached).toHaveBeenCalledTimes(1));
    const outputState = useOutputStore.getState();
    try {
      applyDetached.mockResolvedValueOnce({
        status: 'refused',
        reason: {
          code: 'dependency',
          message: 'The instrument has a new dependency. Reopen audio.',
        },
      });
      await act(async () => (detachedButton() as HTMLButtonElement).click());
      await vi.waitFor(() =>
        expect(popout!.document.querySelector('[data-sonner-toast]')?.textContent).toContain(
          'The instrument has a new dependency.',
        ),
      );
      expect(popout!.document.querySelector('[data-sonner-toast]')?.textContent).not.toMatch(
        /reopen/i,
      );
      expect(document.querySelector('[data-sonner-toast]')).toBeNull();
      await act(async () =>
        popout!.document
          .querySelector<HTMLButtonElement>('[data-sonner-toast] [data-close-button]')!
          .click(),
      );
      await vi.waitFor(() =>
        expect(popout!.document.querySelector('[data-sonner-toast]')).toBeNull(),
      );
    } finally {
      useOutputStore.setState(outputState, true);
    }

    const library = await renderIn(
      <InstrumentEditorPanel instrument={instrument} projectUdos={[]} onOrchestraPatch={patch} />,
    );
    await vi.waitFor(() => expect(library.querySelector('.cm-content')).toBeTruthy());
    expect(library.querySelector('[aria-keyshortcuts$="+Enter"]')).toBeNull();
    const libraryEditor = editorFrom(library, 'Lead Instrument code editor');
    const evaluate = vi.fn();
    const live = await renderIn(
      <SelectedCodeEditor
        value="aTone oscili 0.1, 440"
        ariaLabel="Blue Live"
        onChange={() => {}}
        onEvaluateCode={evaluate}
        evaluateCodeEnabled
      />,
    );
    await vi.waitFor(() => expect(live.querySelector('.cm-content')).toBeTruthy());
    const liveEditor = editorFrom(live, 'Blue Live');
    await act(async () => {
      libraryEditor.focus();
      pressEnter(libraryEditor.contentDOM, true);
      liveEditor.focus();
      pressEnter(liveEditor.contentDOM, false);
    });
    expect(evaluate).toHaveBeenCalledOnce();
    expect(applyDetached).toHaveBeenCalledTimes(2);
    expect(apply).not.toHaveBeenCalled();
  });
});
