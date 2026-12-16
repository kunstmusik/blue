// @vitest-environment jsdom

import { currentCompletions, startCompletion } from '@codemirror/autocomplete';
import { EditorView } from '@codemirror/view';
import { JSDOM } from 'jsdom';
import React, { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import {
  BlueData,
  BSBKnob,
  Machine,
  OpcodeDefinition,
  PolyObject,
  Preset,
  SoundLayer,
} from '@blue/data';
import {
  createScoreObjectEditorDocument,
  type ScoreObjectEditorTargetSnapshot,
} from '../../shared/project-editor';
import { resolveEditorComponent } from '../components/workbench/panels/score-object/editor-registry';
import { applyPatchToDocument } from '../components/workbench/panels/score-object/score-object-document-reducer';
import { chooseAppSelectOption, getAppSelectOptionLabels } from './app-select-test-utils';
import { HostDocumentContext } from '../hooks/use-host-document';
import { usePlaybackStore } from '../stores/playback-store';
import { useProjectStore } from '../stores/project-store';

(
  globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

const testScoreObject = vi.fn();

vi.mock('../components/workbench/panels/score-object/editors/JythonRuntimeStatusIndicator', () => ({
  default: () => <span>Jython status</span>,
}));

const target: ScoreObjectEditorTargetSnapshot = {
  selectionId: 'machine-0',
  selectedObjectType: 'Machine',
  editorObjectType: 'Machine',
  ownerKind: 'timeline',
  displayContext: 'timeline',
  location: { rootGroupIndex: 0, containerPath: [], layerIndex: 0, objectIndex: 0 },
  supportsTimeBehavior: true,
  supportsRepeatPoint: true,
  supportsNoteProcessorChain: true,
};

function makeDocument(machine = new Machine()) {
  const data = new BlueData();
  data.getScore().length = 0;
  const poly = new PolyObject();
  const layer = new SoundLayer();
  layer.push(machine);
  poly.push(layer);
  data.getScore().push(poly);
  const document = createScoreObjectEditorDocument(data, { target });
  if (!document) throw new Error('Expected Machine editor document');
  return document;
}

function retainedMachine() {
  const machine = new Machine();
  machine.setCode('score = "i1 0 1"');
  machine.setNoteText('i <MACHINE_ID> 0 1');
  machine.setComment('clip comment');
  const template = machine.getBlueSynthBuilder();
  template.setInstrumentText('out oscili(0.2, 440)');
  template.setComment('instrument comment');
  template.setEditEnabled(false);
  template.getGraphicInterface().setEditEnabled(true);
  const knob = template.getGraphicInterface().createWidgetByType('BSBKnob');
  if (!(knob instanceof BSBKnob)) throw new Error('Expected a BSB knob');
  knob.objectName = 'gain';
  template.getGraphicInterface().getRootGroup().addChild(knob);
  template.getParameters()[0]?.setAutomationEnabled(true);
  const preset = new Preset();
  preset.setPresetName('Soft');
  preset.setValue('gain', '0.5');
  machine.getPresetGroup()?.presets.push(preset);
  machine.getPresetGroup()?.setCurrentPresetUniqueId(preset.getUniqueId());
  return machine;
}

let container: HTMLDivElement;
let root: Root;

beforeEach(() => {
  usePlaybackStore.setState({ isAuditioning: false, auditionOwner: null });
  testScoreObject.mockReset().mockResolvedValue({ ok: true, output: 'i1 0 1' });
  vi.stubGlobal('blueAPI', { testScoreObject });
  container = document.createElement('div');
  document.body.appendChild(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

async function renderMachine(machine = new Machine()) {
  const document = makeDocument(machine);
  const Editor = resolveEditorComponent(document.editor);
  const onPatch = vi.fn();
  await act(async () =>
    root.render(
      <HostDocumentContext.Provider value={globalThis.document}>
        <Editor document={document} onPatch={onPatch} />
      </HostDocumentContext.Provider>,
    ),
  );
  return { document, onPatch };
}

function button(name: string): HTMLButtonElement {
  const result = [...container.querySelectorAll('button')].find(
    (element) => element.textContent?.trim().toLowerCase() === name.toLowerCase(),
  );
  if (!result) throw new Error(`Button not found: ${name}`);
  return result;
}

function labeledButton(name: RegExp): HTMLButtonElement {
  const result = [...container.querySelectorAll('button')].find((element) =>
    name.test(element.getAttribute('aria-label') ?? ''),
  );
  if (!result) throw new Error(`Labeled control not found: ${name}`);
  return result;
}

describe('Machine editor', () => {
  it('flushes the current Machine before Apply and gives a recoverable failure', async () => {
    const prior = useProjectStore.getState();
    const flush = Promise.withResolvers<void>();
    const flushPendingPatches = vi.fn().mockReturnValue(flush.promise);
    const applyMachineToAudio = vi.fn().mockResolvedValue({
      disposition: 'rejected',
      reason: 'Instrument compilation failed.',
      recovery: 'Correct the reported line and apply again.',
    });
    vi.stubGlobal('blueAPI', { testScoreObject, applyMachineToAudio });
    useProjectStore.setState({
      documentId: 'doc-apply',
      sessionId: 22,
      flushPendingPatches,
    });
    try {
      await renderMachine();
      await act(async () => button('Apply to Audio').click());
      expect(flushPendingPatches).toHaveBeenCalledOnce();
      expect(applyMachineToAudio).not.toHaveBeenCalled();
      flush.resolve();
      await act(async () => {});
      expect(applyMachineToAudio).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          documentId: 'doc-apply',
          sessionId: 22,
          target: expect.objectContaining({ selectionId: target.selectionId }),
          expectedSourceRevision: expect.any(Number),
        }),
      );
      expect(container.querySelector('[role="status"]')?.textContent).toContain(
        'Correct the reported line and apply again.',
      );
    } finally {
      useProjectStore.setState(prior);
    }
  });

  it('offers one editor and defaults to Audio without requiring score code', async () => {
    await renderMachine();
    for (const tab of ['Interface', 'Instrument', 'Automation', 'UDO', 'Comments']) {
      expect(button(tab)).toBeTruthy();
    }
    expect(container.querySelector('input[type="radio"]')).toBeNull();
    const gear = labeledButton(/^Machine Configuration$/);
    expect(button('Test').nextElementSibling).toBe(gear);
    await act(async () => gear.click());
    const dialog = document.querySelector('[role="dialog"]')!;
    expect(dialog.querySelector('h2')?.textContent).toBe('Machine Configuration');
    const output = [...dialog.querySelectorAll<HTMLInputElement>('input[type="radio"]')];
    expect(output.map((option) => option.getAttribute('aria-label'))).toEqual([
      'Audio',
      'Score',
      'Both',
    ]);
    expect(output[0]?.checked).toBe(true);
    expect(dialog.querySelector<HTMLButtonElement>('[data-action-id="apply"]')?.disabled).toBe(
      true,
    );
  });

  it.each([
    ['AUDIO', ['Interface', 'Instrument', 'Automation', 'UDO', 'Comments']],
    ['SCORE', ['Interface', 'Score', 'Comments']],
    ['BOTH', ['Interface', 'Score', 'Instrument', 'Automation', 'UDO', 'Comments']],
  ] as const)('shows only relevant tabs in %s', async (mode, tabs) => {
    const machine = retainedMachine();
    machine.setOutputMode(mode);
    await renderMachine(machine);
    const tabBar = button('Interface').parentElement!;
    expect([...tabBar.querySelectorAll('button')].map((b) => b.textContent?.trim())).toEqual(tabs);
  });

  it.each([
    ['Score', 'AUDIO'],
    ['Instrument', 'SCORE'],
    ['Automation', 'SCORE'],
    ['UDO', 'SCORE'],
  ] as const)('returns to Interface when %s becomes hidden', async (tab, mode) => {
    const machine = retainedMachine();
    machine.setOutputMode('BOTH');
    await renderMachine(machine);
    await act(async () => button(tab).click());
    machine.setOutputMode(mode);
    const before = machine.saveAsXML().toXml();
    const { onPatch } = await renderMachine(machine);
    expect(container.textContent).toContain('Presets');
    expect(onPatch).not.toHaveBeenCalled();
    machine.setOutputMode('BOTH');
    await renderMachine(machine);
    expect(button(tab).className).toContain('border-app-accent');
    machine.setOutputMode(mode);
    expect(machine.saveAsXML().toXml()).toBe(before);
  });

  it('places the shared code lock inside each code tab and submits its existing patch', async () => {
    const machine = retainedMachine();
    machine.setOutputMode('BOTH');
    const { onPatch } = await renderMachine(machine);
    expect(container.textContent).not.toContain('Edit code');
    for (const tab of ['Score', 'Instrument', 'UDO']) {
      await act(async () => button(tab).click());
      const label = [...container.querySelectorAll('label')].find((e) =>
        e.textContent?.includes('Edit code'),
      );
      expect(label).toBeTruthy();
      const checkbox = label!.querySelector('input')!;
      expect(checkbox.checked).toBe(false);
      await act(async () => checkbox.click());
      expect(onPatch).toHaveBeenLastCalledWith(
        expect.objectContaining({
          patch: { machine: { type: 'setEditEnabled', value: true } },
        }),
        expect.objectContaining({ label: 'Change Machine code editing' }),
      );
    }
    await act(async () => button('Automation').click());
    expect(container.textContent).not.toContain('Edit code');
  });

  it.each(['SCORE', 'BOTH'] as const)(
    'opens contextual score help on demand in %s',
    async (mode) => {
      const machine = retainedMachine();
      machine.setOutputMode(mode);
      const { onPatch } = await renderMachine(machine);
      await act(async () => button('Score').click());
      expect(document.querySelector('[role="dialog"]')).toBeNull();
      const help = labeledButton(/score help/i);
      help.focus();
      await act(async () => help.click());
      const dialog = document.querySelector('[role="dialog"]')!;
      expect(dialog.textContent).toContain('i7 0 1');
      expect(dialog.textContent).toContain('i"Lead" 0 1');
      expect(dialog.textContent?.includes('<MACHINE_ID>')).toBe(mode === 'BOTH');
      await act(async () => dialog.querySelector('button')!.click());
      expect(document.querySelector('[role="dialog"]')).toBeNull();
      expect(document.activeElement).toBe(help);
      expect(onPatch).not.toHaveBeenCalled();
    },
  );

  it('hosts score help in a popout and isolates its events and dismissal', async () => {
    const popout = new JSDOM('<!doctype html><html><body></body></html>', {
      pretendToBeVisual: true,
    });
    const popoutDoc = popout.window.document;
    const host = popoutDoc.createElement('div');
    popoutDoc.body.appendChild(host);
    const popoutRoot = createRoot(host);
    const ancestorClick = vi.fn();
    const ancestorMouseDown = vi.fn();
    const machine = retainedMachine();
    machine.setOutputMode('BOTH');
    const snapshot = makeDocument(machine);
    const Editor = resolveEditorComponent(snapshot.editor);
    const render = (shown: boolean) =>
      popoutRoot.render(
        <HostDocumentContext.Provider value={popoutDoc}>
          <div onClick={ancestorClick} onMouseDown={ancestorMouseDown}>
            {shown && <Editor document={snapshot} onPatch={vi.fn()} />}
          </div>
        </HostDocumentContext.Provider>,
      );
    try {
      await act(async () => render(true));
      const scoreTab = [...host.querySelectorAll('button')].find((b) => b.textContent === 'Score')!;
      await act(async () => scoreTab.click());
      const help = host.querySelector<HTMLButtonElement>('[aria-label="Machine score help"]')!;
      const open = async () => {
        help.focus();
        await act(async () => help.click());
        ancestorClick.mockClear();
        ancestorMouseDown.mockClear();
      };
      await open();
      expect(document.querySelector('[role="dialog"]')).toBeNull();
      expect(host.querySelector('[role="dialog"]')).toBeNull();
      const dialog = popoutDoc.querySelector<HTMLElement>('[role="dialog"]')!;
      await act(async () => {
        dialog.dispatchEvent(new popout.window.MouseEvent('mousedown', { bubbles: true }));
        dialog.click();
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      });
      expect(popoutDoc.querySelector('[role="dialog"]')).toBe(dialog);
      expect(ancestorClick).not.toHaveBeenCalled();
      expect(ancestorMouseDown).not.toHaveBeenCalled();
      await act(async () =>
        popout.window.dispatchEvent(
          new popout.window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true }),
        ),
      );
      expect(popoutDoc.querySelector('[role="dialog"]')).toBeNull();
      expect(popoutDoc.activeElement).toBe(help);
      await open();
      const backdrop = popoutDoc.querySelector('[role="presentation"]') as HTMLElement;
      await act(async () => backdrop.click());
      expect(popoutDoc.querySelector('[role="dialog"]')).toBeNull();
      expect(ancestorClick).not.toHaveBeenCalled();
      await open();
      await act(async () => render(false));
      expect(popoutDoc.querySelector('[role="dialog"]')).toBeNull();
    } finally {
      act(() => popoutRoot.unmount());
      popout.window.close();
    }
  });

  it('changes output with a dedicated patch without changing score source', async () => {
    const machine = retainedMachine();
    const { onPatch } = await renderMachine(machine);
    const gear = labeledButton(/^Machine Configuration$/);
    gear.focus();
    await act(async () => gear.click());
    const dialog = document.querySelector('[role="dialog"]')!;
    expect(document.activeElement).toBe(dialog.querySelector('[data-action-id="cancel"]'));
    await act(async () =>
      dialog.querySelector<HTMLInputElement>('input[aria-label="Both"]')!.click(),
    );
    expect(onPatch).not.toHaveBeenCalled();
    expect(button('Instrument')).toBeTruthy();
    await act(async () =>
      dialog.querySelector<HTMLButtonElement>('[data-action-id="apply"]')!.click(),
    );
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    expect(document.activeElement).toBe(gear);
    expect(onPatch).toHaveBeenCalledOnce();
    expect(onPatch.mock.calls[0]?.[0]).toEqual(
      expect.objectContaining({
        type: 'updateTypeSpecificEditor',
        patch: { machine: { type: 'setOutputMode', outputMode: 'BOTH' } },
      }),
    );
    expect(onPatch.mock.calls[0]?.[1]).toMatchObject({ label: 'Change Machine output' });
    expect(machine.getScoreMode()).toBe('SCRIPT');
    expect(machine.getCode()).toBe('score = "i1 0 1"');
    expect(machine.getNoteText()).toBe('i <MACHINE_ID> 0 1');
  });

  it('discards the configuration draft when the editor switches Machines', async () => {
    const { onPatch } = await renderMachine();
    await act(async () => labeledButton(/^Machine Configuration$/).click());
    const dialog = document.querySelector('[role="dialog"]')!;
    await act(async () =>
      dialog.querySelector<HTMLInputElement>('input[aria-label="Both"]')!.click(),
    );

    const next = makeDocument();
    next.target = { ...next.target, selectionId: 'next-machine' };
    const Editor = resolveEditorComponent(next.editor);
    await act(async () =>
      root.render(
        <HostDocumentContext.Provider value={document}>
          <Editor document={next} onPatch={onPatch} />
        </HostDocumentContext.Provider>,
      ),
    );

    expect(document.querySelector('[role="dialog"]')).toBeNull();
    expect(onPatch).not.toHaveBeenCalled();
  });

  it('offers a score source independently of output and explains per-note targets', async () => {
    const machine = retainedMachine();
    machine.setOutputMode('BOTH');
    const { onPatch } = await renderMachine(machine);
    await act(async () => button('Score').click());
    expect(container.textContent).not.toContain('Use <MACHINE_ID>');
    expect(labeledButton(/score help/i)).toBeTruthy();
    const source = labeledButton(/score source/i);
    const options = await getAppSelectOptionLabels(source);
    expect(options.join(' ')).toMatch(/script/i);
    expect(options.join(' ')).toMatch(/score|note/i);
    const scoreTextOption = options.find((option) => /score|note/i.test(option));
    if (!scoreTextOption) throw new Error('Expected a note-text source option');
    await chooseAppSelectOption(source, scoreTextOption);
    expect(onPatch.mock.calls[0]?.[0]).toEqual(
      expect.objectContaining({
        type: 'updateTypeSpecificEditor',
        patch: {
          machine: expect.objectContaining({ type: 'setScoreSource', scoreMode: 'CSOUND_SCORE' }),
        },
      }),
    );
    expect(machine.getOutputMode()).toBe('BOTH');
  });

  it('offers all script languages and enables the command line only for External', async () => {
    const machine = retainedMachine();
    machine.setOutputMode('SCORE');
    machine.setCommandLine('generator --score');
    const { onPatch } = await renderMachine(machine);
    await act(async () => button('Score').click());
    const language = labeledButton(/script language/i);
    expect(await getAppSelectOptionLabels(language)).toEqual([
      'Python',
      'JavaScript',
      'Clojure',
      'External',
    ]);
    expect(container.querySelector('[aria-label="Machine command line"]')).toBeNull();
    await chooseAppSelectOption(language, 'External');
    expect(onPatch).toHaveBeenCalledWith(
      expect.objectContaining({
        patch: {
          machine: { type: 'setScoreSource', scoreMode: 'SCRIPT', languageType: 'EXTERNAL' },
        },
      }),
      expect.anything(),
    );
    machine.setLanguageType('EXTERNAL');
    await renderMachine(machine);
    const command = container.querySelector<HTMLInputElement>(
      '[aria-label="Machine command line"]',
    );
    expect(command?.readOnly).toBe(true);
    expect(command?.value).toBe('generator --score');
    machine.setLanguageType('PYTHON');
    await renderMachine(machine);
    expect(container.querySelector('[aria-label="Machine command line"]')).toBeNull();
    machine.setLanguageType('EXTERNAL');
    machine.setEditEnabled(true);
    await renderMachine(machine);
    expect(
      container.querySelector<HTMLInputElement>('[aria-label="Machine command line"]')?.value,
    ).toBe('generator --score');
  });

  it('retains hidden private content and keeps clip comments accessible in Score mode', async () => {
    const machine = retainedMachine();
    machine.setOutputMode('SCORE');
    await renderMachine(machine);
    expect(container.textContent).not.toContain('inactive in Score');
    expect(
      [...container.querySelectorAll('button')].some((b) => b.textContent === 'Instrument'),
    ).toBe(false);
    expect(machine.getBlueSynthBuilder().getInstrumentText()).toBe('out oscili(0.2, 440)');
    await act(async () => button('Comments').click());
    expect(
      [...container.querySelectorAll('textarea,input')].map((e) => (e as HTMLInputElement).value),
    ).toContain('clip comment');
    expect(machine.getBlueSynthBuilder().getComment()).toBe('instrument comment');
    expect(machine.isEditEnabled()).toBe(false);
    expect(machine.getGraphicInterface().isEditEnabled()).toBe(true);
  });

  it('applies the authoring lock to both code editors without changing the layout lock', async () => {
    const machine = retainedMachine();
    machine.setOutputMode('BOTH');
    await renderMachine(machine);
    await act(async () => button('Score').click());
    expect(container.querySelector('.cm-content')?.getAttribute('contenteditable')).toBe('false');
    await act(async () => button('Instrument').click());
    const content = container.querySelector('[aria-hidden="false"] .cm-content');
    expect(content?.getAttribute('contenteditable')).toBe('false');
    expect(machine.getGraphicInterface().isEditEnabled()).toBe(true);
  });

  it('shows the shared control, preset and automation after changing tabs', async () => {
    const machine = retainedMachine();
    machine.setEditEnabled(true);
    await renderMachine(machine);
    expect(container.textContent).toContain('Presets');
    expect(
      [...container.querySelectorAll('input')].some((input) => input.value.includes('Soft')),
    ).toBe(true);
    expect(container.querySelector('[data-widget-id]')).not.toBeNull();
    await act(async () => button('Automation').click());
    expect(container.textContent).toMatch(/automations/i);
    expect(container.textContent).toContain('gain');
    await act(async () => button('Interface').click());
    expect(
      [...container.querySelectorAll('input')].some((input) => input.value.includes('Soft')),
    ).toBe(true);
  });

  it('discards the configuration draft and restores focus in the popout', async () => {
    const popout = new JSDOM('<!doctype html><html><body></body></html>', {
      pretendToBeVisual: true,
    });
    const popoutDoc = popout.window.document;
    const host = popoutDoc.createElement('div');
    popoutDoc.body.appendChild(host);
    const popoutRoot = createRoot(host);
    const onPatch = vi.fn();
    try {
      const snapshot = makeDocument();
      const Editor = resolveEditorComponent(snapshot.editor);
      await act(async () => {
        popoutRoot.render(
          <HostDocumentContext.Provider value={popoutDoc}>
            <Editor document={snapshot} onPatch={onPatch} />
          </HostDocumentContext.Provider>,
        );
      });
      const gear = host.querySelector<HTMLButtonElement>('[aria-label="Machine Configuration"]')!;
      gear.focus();
      await act(async () => gear.click());
      expect(document.querySelector('[role="dialog"]')).toBeNull();
      expect(host.querySelector('[role="dialog"]')).toBeNull();
      const dialog = popoutDoc.querySelector('[role="dialog"]')!;
      const cancel = dialog.querySelector<HTMLButtonElement>('[data-action-id="cancel"]')!;
      expect(popoutDoc.activeElement).toBe(cancel);
      await act(async () =>
        dialog.querySelector<HTMLInputElement>('input[aria-label="Score"]')!.click(),
      );
      await act(async () => {
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
      });
      expect(popoutDoc.querySelector('[role="dialog"]')).toBe(dialog);
      await act(async () => {
        popout.window.dispatchEvent(new popout.window.KeyboardEvent('keydown', { key: 'Escape' }));
      });
      expect(popoutDoc.querySelector('[role="dialog"]')).toBeNull();
      expect(popoutDoc.activeElement).toBe(gear);
      expect(onPatch).not.toHaveBeenCalled();
      await act(async () => gear.click());
      const reopened = popoutDoc.querySelector('[role="dialog"]')!;
      expect(reopened.querySelector<HTMLInputElement>('input[aria-label="Audio"]')?.checked).toBe(
        true,
      );
      await act(async () =>
        reopened.querySelector<HTMLButtonElement>('[data-action-id="cancel"]')!.click(),
      );
      expect(popoutDoc.querySelector('[role="dialog"]')).toBeNull();
      expect(onPatch).not.toHaveBeenCalled();
    } finally {
      act(() => popoutRoot.unmount());
      popout.window.close();
    }
  });

  it.each([
    ['SCORE', 'CSOUND_SCORE'],
    ['BOTH', 'CSOUND_SCORE'],
    ['SCORE', 'SCRIPT'],
    ['BOTH', 'SCRIPT'],
  ] as const)('completes replacements in %s %s', async (mode, source) => {
    const machine = retainedMachine();
    machine.setOutputMode(mode);
    machine.setScoreMode(source);
    machine.setNoteText('<');
    machine.setCode('<');
    machine.setLanguageType('JAVASCRIPT');
    await renderMachine(machine);
    await act(async () => button('Score').click());
    const view = EditorView.findFromDOM(container.querySelector<HTMLElement>('.cm-editor')!)!;
    await act(async () => {
      view.dispatch({ selection: { anchor: 1 } });
      startCompletion(view);
    });
    await vi.waitFor(() => {
      const labels = currentCompletions(view.state).map((item) => item.label);
      expect(labels).toContain('<gain>');
      expect(labels.includes('<MACHINE_ID>')).toBe(mode === 'BOTH');
    });
  });

  it.each(['comment', 'commandLine'] as const)(
    'groups %s keystrokes across spaces until the pause',
    async (field) => {
      vi.useFakeTimers();
      try {
        const machine = new Machine();
        machine.setOutputMode('SCORE');
        machine.setLanguageType('EXTERNAL');
        machine.setEditEnabled(true);
        const { onPatch } = await renderMachine(machine);
        const isComment = field === 'comment';
        await act(async () => button(isComment ? 'Comments' : 'Score').click());
        const input = container.querySelector<HTMLInputElement | HTMLTextAreaElement>(
          `[aria-label="Machine ${isComment ? 'comment' : 'command line'}"]`,
        )!;
        input.focus();
        const setValue = Object.getOwnPropertyDescriptor(
          Object.getPrototypeOf(input),
          'value',
        )!.set!;
        for (const [value, character] of [
          ['a', 'a'],
          ['a ', ' '],
          ['a b', 'b'],
        ]) {
          await act(async () => {
            setValue.call(input, value);
            input.setSelectionRange(value.length, value.length);
            input.dispatchEvent(
              new InputEvent('input', { data: character, inputType: 'insertText', bubbles: true }),
            );
          });
        }
        expect(onPatch.mock.calls.map((call) => call[1]?.phase)).toEqual([
          'begin',
          'update',
          'update',
        ]);
        await act(async () => vi.advanceTimersByTimeAsync(500));
        const metadata = onPatch.mock.calls.map((call) => call[1]);
        expect(metadata.map((item) => item?.phase)).toEqual(['begin', 'update', 'update', 'end']);
        expect(new Set(metadata.map((item) => item?.gestureId)).size).toBe(1);
        expect(metadata[3]?.fieldId).toBe(`score-object:machine-0:${field}`);
      } finally {
        vi.useRealTimers();
      }
    },
  );

  it('allows inspecting a locked UDO while blocking edits', async () => {
    const machine = retainedMachine();
    const udo = new OpcodeDefinition();
    udo.setName('LockedOpcode');
    machine.getBlueSynthBuilder().getOpcodeList().addOpcode(udo);
    const { onPatch } = await renderMachine(machine);
    await act(async () => button('UDO').click());
    expect(button('Add').disabled).toBe(true);
    const row = [...container.querySelectorAll('tbody tr')].find((entry) =>
      entry.textContent?.includes('LockedOpcode'),
    ) as HTMLElement;
    await act(async () => row.click());
    expect(container.querySelector<HTMLInputElement>('input[value="LockedOpcode"]')?.readOnly).toBe(
      true,
    );
    expect(container.querySelector('.cm-content')?.getAttribute('contenteditable')).toBe('false');
    expect(button('Test Opcode').disabled).toBe(false);
    expect(onPatch).not.toHaveBeenCalled();
  });

  it.each([false, true])(
    'cancels automation edits in the hosting document (popout=%s)',
    async (isPopout) => {
      const popout = isPopout
        ? new JSDOM('<!doctype html><body></body>', { pretendToBeVisual: true })
        : null;
      const hostDoc = popout?.window.document ?? globalThis.document;
      const host = hostDoc.createElement('div');
      hostDoc.body.appendChild(host);
      const dialogRoot = createRoot(host);
      const editorDocument = makeDocument(retainedMachine());
      const Editor = resolveEditorComponent(editorDocument.editor);
      const onPatch = vi.fn();
      try {
        await act(async () =>
          dialogRoot.render(
            <HostDocumentContext.Provider value={hostDoc}>
              <Editor document={editorDocument} onPatch={onPatch} />
            </HostDocumentContext.Provider>,
          ),
        );
        const findButton = (label: string) =>
          [...host.querySelectorAll('button')].find(
            (element) => element.textContent?.trim() === label,
          )!;
        await act(async () => findButton('Automation').click());
        const edit = findButton('Edit');
        edit.focus();
        await act(async () => edit.click());
        const dialog = hostDoc.querySelector('[aria-modal="true"]')!;
        expect(dialog.textContent).toContain('Choose Parameters');
        expect(hostDoc.activeElement?.textContent).toBe('Cancel');
        await act(async () =>
          dialog.querySelector<HTMLInputElement>('[aria-label="gain"]')!.click(),
        );
        await act(async () =>
          hostDoc.activeElement?.dispatchEvent(
            new (hostDoc.defaultView ?? window).KeyboardEvent('keydown', {
              key: 'Escape',
              bubbles: true,
            }),
          ),
        );
        expect(hostDoc.querySelector('[aria-modal="true"]')).toBeNull();
        expect(hostDoc.activeElement).toBe(edit);
        expect(onPatch).not.toHaveBeenCalled();
      } finally {
        act(() => dialogRoot.unmount());
        host.remove();
        popout?.window.close();
      }
    },
  );

  it('applies optimistic Machine patches without mutating the original snapshot', () => {
    const original = makeDocument(retainedMachine());
    if (original.editor.kind !== 'machine') throw new Error('Expected Machine editor');
    const before = structuredClone(original);
    const knob = original.editor.bsbInstrument.widgetTree.children[0];
    if (!knob) throw new Error('Expected the shared knob');
    const patches = [
      { type: 'setOutputMode', outputMode: 'BOTH' },
      { type: 'setScoreSource', scoreMode: 'CSOUND_SCORE' },
      { type: 'setScoreText', field: 'noteText', value: 'i <MACHINE_ID> 2 1' },
      { type: 'setInstrument', field: 'instrumentText', value: 'out 0.25' },
      {
        type: 'bsbInterface',
        patch: { type: 'updateWidgetProperties', widgetId: knob.id, properties: { value: 0.75 } },
      },
    ] as const;
    const next = patches.reduce(
      (doc, machine) =>
        applyPatchToDocument(doc, {
          type: 'updateTypeSpecificEditor',
          target,
          patch: { machine },
        }),
      original,
    );
    expect(next.editor).toMatchObject({
      kind: 'machine',
      outputMode: 'BOTH',
      hasPrivateInstrument: true,
      hasCustomScore: true,
      scoreMode: 'CSOUND_SCORE',
      code: 'score = "i1 0 1"',
      noteText: 'i <MACHINE_ID> 2 1',
      bsbInstrument: { instrumentText: 'out 0.25' },
    });
    if (next.editor.kind !== 'machine') throw new Error('Expected Machine editor');
    expect(next.editor.bsbInstrument.widgetTree.children[0].value).toBe(0.75);
    expect(original).toEqual(before);
  });

  it('tests the default Machine with the keyboard shortcut', async () => {
    const { document } = await renderMachine();
    const test = button('Test');
    await act(async () => {
      test.dispatchEvent(new KeyboardEvent('keydown', { key: 't', ctrlKey: true, bubbles: true }));
    });
    expect(testScoreObject).toHaveBeenCalledExactlyOnceWith({ target: document.target });
  });

  it('shows a rejected Test in a modal and returns focus on dismissal', async () => {
    const error = 'Could not run cmask.\nCheck the external command.';
    const failedTest = Promise.withResolvers<{ ok: false; error: string }>();
    testScoreObject.mockReturnValue(failedTest.promise);
    await renderMachine();
    const testButton = button('Test');
    testButton.focus();
    await act(async () => testButton.click());
    expect(testButton.getAttribute('aria-disabled')).toBe('true');
    expect(document.activeElement).toBe(testButton);
    await act(async () => testButton.click());
    expect(testScoreObject).toHaveBeenCalledOnce();
    await act(async () => failedTest.resolve({ ok: false, error }));

    const dialog = document.querySelector('[role="alertdialog"]')!;
    const close = dialog.querySelector('button')!;
    expect(container.textContent).not.toContain(error);
    expect(dialog.querySelector('h2')?.textContent).toBe('Score generation failed');
    expect(dialog.querySelector('pre')?.textContent).toBe(error);
    expect(document.activeElement).toBe(close);

    await act(async () => {
      close.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    });
    expect(document.querySelector('[role="alertdialog"]')).toBeNull();
    expect(document.activeElement).toBe(testButton);
  });

  it.each(['timeline', 'instance'] as const)(
    'leaves auditioning to the score for a %s placement',
    async (placement) => {
      const document = makeDocument();
      if (placement === 'instance')
        document.target = { ...document.target, ownerKind: 'library', displayContext: 'instance' };
      const Editor = resolveEditorComponent(document.editor);
      const stop = vi.spyOn(usePlaybackStore.getState(), 'stopAuditioning').mockResolvedValue();
      usePlaybackStore.setState({ isAuditioning: true, auditionOwner: {} });
      try {
        await act(async () => root.render(<Editor document={document} onPatch={vi.fn()} />));
        expect(button('Test')).toBeTruthy();
        expect(
          [...container.querySelectorAll('button')].some((control) =>
            control.textContent?.toLowerCase().includes('audition'),
          ),
        ).toBe(false);
        await act(async () => root.render(<div />));
        expect(stop).not.toHaveBeenCalled();
      } finally {
        stop.mockRestore();
      }
    },
  );

  it('does not start an audition if closed while preparing its draft', async () => {
    let release!: () => void;
    const preparePreview = () =>
      new Promise<void>((resolve) => {
        release = resolve;
      });
    const audition = vi
      .spyOn(usePlaybackStore.getState(), 'auditionScoreObjects')
      .mockResolvedValue();
    try {
      const document = makeDocument();
      const Editor = resolveEditorComponent(document.editor);
      await act(async () =>
        root.render(
          <Editor
            document={document}
            onPatch={vi.fn()}
            librarySessionId="draft-1"
            preparePreview={preparePreview}
          />,
        ),
      );
      await act(async () => button('Audition').click());
      await act(async () => root.render(<div />));
      await act(async () => release());
      expect(audition).not.toHaveBeenCalled();
    } finally {
      audition.mockRestore();
    }
  });

  it('waits for the library draft and stops its audition when the editor closes', async () => {
    const audition = vi
      .spyOn(usePlaybackStore.getState(), 'auditionScoreObjects')
      .mockResolvedValue();
    const stop = vi.spyOn(usePlaybackStore.getState(), 'stopAuditioning').mockResolvedValue();
    try {
      const document = makeDocument();
      const Editor = resolveEditorComponent(document.editor);
      const preparePreview = vi.fn(async () => {});
      await act(async () =>
        root.render(
          <Editor
            document={document}
            onPatch={vi.fn()}
            librarySessionId="draft-1"
            preparePreview={preparePreview}
          />,
        ),
      );
      await act(async () => button('Audition').click());
      expect(preparePreview).toHaveBeenCalledOnce();
      expect(audition).toHaveBeenCalledWith({ librarySessionId: 'draft-1' }, expect.any(Object));
      usePlaybackStore.setState({
        isAuditioning: true,
        auditionLibrarySessionId: 'draft-1',
        auditionOwner: audition.mock.calls[0]?.[1],
      });
      await act(async () => root.render(<div />));
      expect(stop).toHaveBeenCalledOnce();
    } finally {
      usePlaybackStore.setState({ isAuditioning: false, auditionLibrarySessionId: null });
      audition.mockRestore();
      stop.mockRestore();
    }
  });
});
