import '../styles/index.css';

import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { Toaster } from 'sonner';
import { expect, it, vi } from 'vite-plus/test';
import type { ArrangementRowSnapshot } from '../../shared/project-editor';
import { PanelToasts } from '../components/workbench/PanelToasts';
import { useCodeEvaluation } from '../components/workbench/panels/editors/use-code-evaluation';
import ArrangementPanel from '../components/workbench/panels/orchestra/ArrangementPanel';
import { HostDocumentContext } from '../hooks/use-host-document';

const rows: ArrangementRowSnapshot[] = ['1', '2'].map((assignmentId) => ({
  assignmentId,
  enabled: true,
  editable: true,
  instrumentName: 'Test instrument',
  instrumentType: 'generic',
  instrumentSummary: 'GenericInstrument',
}));

function EvaluateButton() {
  const { onEvaluateCode } = useCodeEvaluation('orc', 'GlobalOrchestraTopComponent');
  return (
    <button type="button" onClick={() => onEvaluateCode('iExample = 1')}>
      Evaluate
    </button>
  );
}

it.each(['docked', 'detached'] as const)(
  'shows and dismisses Arrangement and evaluation errors in the %s panel window',
  async (location) => {
    const popout =
      location === 'detached'
        ? window.open('about:blank', 'workbench-panel-errors', 'popup,width=850,height=700')
        : null;
    if (location === 'detached' && !popout) throw new Error('Could not open the panel test window');
    const hostDocument = popout?.document ?? document;
    if (popout)
      for (const style of document.head.querySelectorAll('style, link[rel="stylesheet"]'))
        hostDocument.head.appendChild(style.cloneNode(true));
    const mount = (doc: Document): [Root, HTMLElement] => {
      const element = doc.body.appendChild(doc.createElement('div'));
      return [createRoot(element), element];
    };
    const [main, mainElement] = mount(document);
    const [panel, panelElement] = mount(hostDocument);
    const originalApi = window.blueAPI;
    const evaluateCode = vi.fn<typeof originalApi.evaluateCode>().mockResolvedValue({
      ok: false,
      message: 'Csound reported an evaluation error.',
    });
    window.blueAPI = { ...originalApi, evaluateCode };

    const toast = () => hostDocument.querySelector<HTMLElement>('[data-sonner-toast]');
    const dismiss = async () => {
      const close = toast()?.querySelector<HTMLButtonElement>('[data-close-button]');
      expect(close).toBeTruthy();
      await act(async () => close!.click());
      await vi.waitFor(() => expect(toast()).toBeNull());
    };
    try {
      await act(async () => {
        main.render(<Toaster closeButton />);
        panel.render(
          <HostDocumentContext.Provider value={hostDocument}>
            <PanelToasts>
              <ArrangementPanel
                rows={rows}
                selectedAssignmentId={null}
                onSelectAssignment={vi.fn()}
                onOrchestraPatch={vi.fn()}
                projectSessionId={1}
                projectRevision={1}
              />
              <EvaluateButton />
            </PanelToasts>
          </HostDocumentContext.Provider>,
        );
      });
      const assignmentId = panelElement.querySelector<HTMLInputElement>(
        'input[aria-label="Instrument ID"]',
      )!;
      await act(async () => {
        assignmentId.focus();
        assignmentId.value = '2';
        assignmentId.blur();
      });
      await vi.waitFor(() => expect(toast()?.textContent).toContain('already in use'));
      expect(toast()?.getBoundingClientRect().height).toBeGreaterThan(0);
      if (popout) expect(document.querySelector('[data-sonner-toast]')).toBeNull();
      await dismiss();

      const evaluate = [...panelElement.querySelectorAll('button')].find(
        (button) => button.textContent === 'Evaluate',
      )!;
      await act(async () => evaluate.click());
      expect(evaluateCode).toHaveBeenCalledOnce();
      await vi.waitFor(() => expect(toast()?.textContent).toContain('evaluation error'));
      if (popout) expect(document.querySelector('[data-sonner-toast]')).toBeNull();
      await dismiss();

      evaluateCode.mockRejectedValueOnce(new Error('Csound connection closed.'));
      await act(async () => evaluate.click());
      await vi.waitFor(() => expect(toast()?.textContent).toContain('Csound connection closed.'));
      expect(toast()?.textContent).not.toContain('Error: Csound connection closed.');
      await dismiss();
    } finally {
      await act(async () => {
        panel.unmount();
        main.unmount();
      });
      expect(toast()).toBeNull();
      panelElement.remove();
      mainElement.remove();
      popout?.close();
      window.blueAPI = originalApi;
    }
  },
);
