import { EditorView } from '@codemirror/view';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { toast, Toaster } from 'sonner';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { page, userEvent } from 'vite-plus/test/browser';
import type {
  LiveOrchestraApplyRequest,
  LiveOrchestraStatusSnapshot,
} from '../../shared/live-orchestra';
import type {
  GenericInstrumentSnapshot,
  TrackInstrumentEditorPatchRequest,
  TrackInstrumentEditorPatchResult,
} from '../../shared/project-editor';
import TrackInstrumentEditorPage from '../components/track-instrument-editor/TrackInstrumentEditorPage';
import { useLibraryStore } from '../stores/library-store';
import { useOutputStore } from '../stores/output-store';
import '../styles/index.css';

const owner = { kind: 'track', key: '7:9' } as const;
const track = {
  rootGroupId: 'editor-group',
  trackId: 'editor-track',
  projectSessionId: 2,
  projectRevision: 3,
};
const instrument: GenericInstrumentSnapshot = {
  assignmentId: track.trackId,
  type: 'generic',
  name: 'Lead',
  enabled: true,
  comment: '',
  text: 'aTone oscili 0.1, 440',
  globalOrc: '',
  globalSco: '',
  udolist: [],
};

function status(version = '2', authoredDigest?: string): LiveOrchestraStatusSnapshot {
  return {
    documentId: 'track-editor-project',
    generation: '5',
    sequence: version,
    owners: [
      {
        owner,
        publicId: 'Track 1',
        authored: { version, label: `Version ${version}` },
        authoredDigest,
        accepted: { version: '1', label: 'Version 1' },
        pendingCorrelation: null,
        activity: true,
        state: 'edited',
      },
    ],
  };
}

describe('detached Track instrument Apply to Audio', () => {
  const button = page.getByRole('button', { name: 'Apply to Audio', exact: true });
  const apply = vi.fn(async (request: LiveOrchestraApplyRequest) => ({
    status: 'accepted' as const,
    correlation: request.correlation,
  }));
  const save =
    vi.fn<
      (request: TrackInstrumentEditorPatchRequest) => Promise<TrackInstrumentEditorPatchResult>
    >();
  let canonical: LiveOrchestraStatusSnapshot;
  const getStatus = vi.fn(async () => canonical);
  const detachAudio = vi.fn();
  const detachDocument = vi.fn();
  let publishAudio: (next: LiveOrchestraStatusSnapshot) => void;
  let root: Root | null;
  let container: HTMLDivElement;
  let previous: { api: Window['blueAPI']; title: string; url: string; state: unknown };
  let outputState: ReturnType<typeof useOutputStore.getState>;
  let libraryState: ReturnType<typeof useLibraryStore.getState>;

  beforeEach(() => {
    previous = {
      api: window.blueAPI,
      title: document.title,
      url: location.href,
      state: history.state,
    };
    outputState = useOutputStore.getState();
    libraryState = useLibraryStore.getState();
    const url = new URL(location.href);
    for (const [key, value] of Object.entries(track)) url.searchParams.set(key, String(value));
    history.replaceState(previous.state, '', url);
    canonical = status();
    apply.mockClear();
    save.mockReset();
    getStatus.mockReset().mockImplementation(async () => canonical);
    detachAudio.mockClear();
    detachDocument.mockClear();
    window.blueAPI = {
      ...previous.api,
      getTrackInstrumentEditorDocument: async () => ({ track, instrument, projectUdos: [] }),
      updateTrackInstrumentEditorDocument: save,
      onProjectDocumentUpdated: () => detachDocument,
      getLiveOrchestraStatus: getStatus,
      onLiveOrchestraStatus: (listener) => {
        publishAudio = listener;
        return detachAudio;
      },
      applyLiveOrchestra: apply,
    };
    container = document.createElement('div');
    document.body.appendChild(container);
    root = createRoot(container);
  });

  afterEach(async () => {
    await act(async () => {
      toast.dismiss();
      root?.unmount();
    });
    container.remove();
    window.blueAPI = previous.api;
    document.title = previous.title;
    history.replaceState(previous.state, '', previous.url);
    useLibraryStore.setState(libraryState, true);
    useOutputStore.setState(outputState, true);
  });

  async function mountEditor(): Promise<EditorView> {
    await act(async () =>
      root!.render(
        <>
          <TrackInstrumentEditorPage />
          <Toaster />
          <button type="button">Outside Track editor</button>
        </>,
      ),
    );
    await expect.element(button).toBeEnabled();
    const editor = container.querySelector<HTMLElement>('.cm-editor');
    expect(editor).not.toBeNull();
    const view = EditorView.findFromDOM(editor!);
    expect(view).not.toBeNull();
    return view!;
  }

  it('shows the failed Apply diagnostic in the Track editor window', async () => {
    await mountEditor();
    apply.mockRejectedValueOnce(new Error('Unknown opcode in Track body'));
    await button.click();
    // Activate the toast by keyboard while it slides into view.
    const show = page.getByRole('button', { name: 'Show Output' });
    await expect.element(show).toBeVisible();
    (show.element() as HTMLButtonElement).focus();
    await userEvent.keyboard('{Enter}');
    const dialog = page.getByRole('dialog', { name: 'Instrument output' });
    await expect.element(dialog).toBeVisible();
    expect(dialog.element().textContent).toContain('Unknown opcode in Track body');
    await dialog.getByRole('button', { name: 'Close' }).click();
    expect(container.querySelector('dialog')?.open).toBe(false);
  });

  it('links a Track compile failure to the workbench Csound output and safely reuses its dialog', async () => {
    const openCsoundOutput = vi.fn(async () => true);
    window.blueAPI.showTrackInstrumentCsoundOutput = openCsoundOutput;
    await mountEditor();
    await button.click();
    await vi.waitFor(() => expect(apply).toHaveBeenCalledOnce());
    const preparing = {
      ...canonical.owners[0]!,
      state: 'preparing',
      pendingCorrelation: apply.mock.calls[0]![0].correlation,
    } as const;
    await act(async () => publishAudio({ ...canonical, sequence: '3', owners: [preparing] }));
    await expect.element(button).toHaveAttribute('aria-busy', 'true');
    await expect
      .element(button)
      .toHaveAttribute(
        'aria-description',
        'Preparing · Project Version 2 · New notes Version 1. Preparing the instrument for audio…',
      );
    await act(async () => {
      const control = button.element() as HTMLButtonElement;
      control.blur();
      control.focus();
    });
    await vi.waitFor(() =>
      expect(document.querySelector('[role="tooltip"]')?.textContent).toContain(
        'Preparing the instrument for audio…',
      ),
    );
    await userEvent.keyboard('{Escape}');
    await expect.element(page.getByRole('tooltip')).not.toBeInTheDocument();

    await act(async () =>
      publishAudio({
        ...canonical,
        sequence: '4',
        owners: [
          {
            ...preparing,
            state: 'failed',
            pendingCorrelation: null,
            reason: {
              code: 'compile-failure',
              message: 'Csound could not prepare the private source. See Csound output.',
            },
          },
        ],
      }),
    );
    const show = (await page
      .getByRole('button', { name: 'Show Output' })
      .findElement()) as HTMLButtonElement;
    const modal = container.querySelector('dialog')!;
    const showModal = vi.spyOn(modal, 'showModal');
    await act(async () => {
      show.click();
      show.click();
    });
    expect(showModal).toHaveBeenCalledOnce();
    const dialog = page.getByRole('dialog', { name: 'Instrument output' });
    await expect.element(dialog).toBeVisible();
    await dialog.getByRole('button', { name: 'Open Csound Output' }).click();
    expect(openCsoundOutput).toHaveBeenCalledExactlyOnceWith({ track });
    await expect.element(dialog).not.toBeInTheDocument();
  });

  it('applies the focused body shortcut to the Track owner and refuses a conflicting body', async () => {
    const editor = await mountEditor();
    const modifier = /Mac|iPhone|iPad|iPod/.test(navigator.platform) ? 'Meta' : 'Control';
    const shortcut = `{${modifier}>}{Shift>}{Enter}{/Shift}{/${modifier}}`;
    const outside = page.getByRole('button', { name: 'Outside Track editor' });
    await act(async () => {
      (outside.element() as HTMLButtonElement).focus();
      expect(document.activeElement).toBe(outside.element());
      await userEvent.keyboard(shortcut);
    });
    expect(apply).not.toHaveBeenCalled();
    expect(getStatus).toHaveBeenCalledTimes(1);

    canonical = status('3', '0'.repeat(64));
    await act(async () => {
      editor.focus();
      expect(document.activeElement).toBe(editor.contentDOM);
      await userEvent.keyboard(shortcut);
    });
    await expect.element(page.getByText('Could not apply instrument Track 1')).toBeVisible();
    expect(apply).not.toHaveBeenCalled();
    await expect.element(button).toBeEnabled();

    canonical = status('4');
    await act(async () => userEvent.keyboard(shortcut));
    await vi.waitFor(() =>
      expect(apply).toHaveBeenCalledExactlyOnceWith({
        documentId: canonical.documentId,
        generation: canonical.generation,
        owner,
        expectedVersion: '4',
        correlation: expect.any(String),
      }),
    );
    expect(save).not.toHaveBeenCalled();
    expect(editor.state.doc.toString()).toBe(instrument.text);
  });

  it('settles an IME edit and waits for its Track patch before submitting Apply once', async () => {
    const editor = await mountEditor();
    const update = Promise.withResolvers<TrackInstrumentEditorPatchResult>();
    save.mockReturnValueOnce(update.promise);
    const text = instrument.text + '1';
    await act(async () => {
      editor.focus();
      editor.contentDOM.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
      editor.dispatch({
        changes: { from: editor.state.doc.length, insert: '1' },
        userEvent: 'input.type.compose',
      });
    });
    expect(save).not.toHaveBeenCalled();
    await act(async () => {
      const control = button.element() as HTMLButtonElement;
      control.click();
      control.click();
    });
    expect(save).not.toHaveBeenCalled();
    expect(apply).not.toHaveBeenCalled();

    await act(async () => {
      editor.contentDOM.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }));
    });
    await vi.waitFor(() =>
      expect(save).toHaveBeenCalledExactlyOnceWith({
        track,
        patch: { text },
        historyContext: expect.objectContaining({ expectedRevision: track.projectRevision }),
      }),
    );
    expect(apply).not.toHaveBeenCalled();

    await act(async () => {
      canonical = status('3');
      update.resolve({
        status: 'applied',
        snapshot: {
          track: { ...track, projectRevision: 4 },
          instrument: { ...instrument, text },
          projectUdos: [],
        },
      });
    });
    await vi.waitFor(() =>
      expect(apply).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({ expectedVersion: '3', owner }),
      ),
    );
  });

  it('ignores old status and cancels an in-flight Apply on page navigation', async () => {
    await mountEditor();
    await act(async () => {
      publishAudio(status('4'));
      publishAudio(status('3'));
    });
    await expect
      .element(button)
      .toHaveAttribute('aria-description', 'Edited · Project Version 4 · New notes Version 1');
    const inFlight = Promise.withResolvers<LiveOrchestraStatusSnapshot>();
    getStatus.mockReturnValueOnce(inFlight.promise);
    await act(async () => (button.element() as HTMLButtonElement).click());
    await vi.waitFor(() => expect(getStatus).toHaveBeenCalledTimes(2));

    await act(async () => {
      window.dispatchEvent(new PageTransitionEvent('pagehide'));
      inFlight.resolve(status('4'));
    });
    await expect.element(button).toBeEnabled();
    expect(apply).not.toHaveBeenCalled();

    await act(async () => root!.unmount());
    root = null;
    expect(detachAudio).toHaveBeenCalledOnce();
    expect(detachDocument).toHaveBeenCalledOnce();
  });
});
