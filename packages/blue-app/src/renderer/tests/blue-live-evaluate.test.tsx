// @vitest-environment jsdom

import { EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { toast } from 'sonner';
import type { SharedPlaybackStatus } from '../../shared/clip-playback';
import { createJavaBlueCsoundEditorMenuItems } from '../components/workbench/panels/editors/csound-editor-menu';
import { useCodeEvaluation } from '../components/workbench/panels/editors/use-code-evaluation';
import { describe, expect, it, vi } from 'vite-plus/test';
import {
  createEvaluateCodeKeyBindings,
  createEvaluateCodeKeymapExtension,
  getEvaluableCodeRange,
  evaluateCodeFromEditor,
} from '../components/workbench/panels/editors/csound-editor-evaluation';

describe('Editor context menu enablement (T075)', () => {
  it('evaluate code keybinding module loads', () => {
    expect(createEvaluateCodeKeyBindings).toBeDefined();
    expect(getEvaluableCodeRange).toBeDefined();
    expect(evaluateCodeFromEditor).toBeDefined();
  });

  it('createEvaluateCodeKeyBindings returns Cmd-Enter and Ctrl-Enter', () => {
    const bindings = createEvaluateCodeKeyBindings(
      'orc',
      () => vi.fn(),
      () => true,
    );
    expect(bindings).toHaveLength(2);
    expect(bindings[0].key).toBe('Cmd-Enter');
    expect(bindings[1].key).toBe('Ctrl-Enter');
  });

  it('handles a disabled shortcut once without extracting any text', () => {
    const unavailable = vi.fn();
    const submit = vi.fn();
    const bindings = createEvaluateCodeKeyBindings(
      'orc',
      () => submit,
      () => false,
      unavailable,
    );
    expect(bindings[0]!.run!({} as EditorView)).toBe(true);
    expect(unavailable).toHaveBeenCalledOnce();
    expect(submit).not.toHaveBeenCalled();
  });
});

describe('Cmd-Return shortcut tests (T076)', () => {
  it('keymap extension is created without error', () => {
    const ext = createEvaluateCodeKeymapExtension(
      'orc',
      () => vi.fn(),
      () => true,
    );
    expect(ext).toBeDefined();
  });

  it('keymap extension works for sco mode', () => {
    const ext = createEvaluateCodeKeymapExtension(
      'sco',
      () => vi.fn(),
      () => true,
    );
    expect(ext).toBeDefined();
  });
});

it('preserves the selection, line and complete orchestra block verbatim', () => {
  const doc = '  instr 4\n  a1 init 0  \n endin  ';
  const state = EditorState.create({ doc, selection: { anchor: 15 } });
  expect(getEvaluableCodeRange(state, 'orc')?.text).toBe(doc);
  expect(getEvaluableCodeRange(state, 'sco')?.text).toBe('  a1 init 0  ');
  expect(
    getEvaluableCodeRange(EditorState.create({ doc, selection: { anchor: 10, head: 23 } }), 'orc')
      ?.text,
  ).toBe(doc.slice(10, 23));
});
it.each(['composing', 'compositionStarted'])(
  'consumes Evaluate during %s without submitting text',
  (phase) => {
    const submit = vi.fn();
    const binding = createEvaluateCodeKeyBindings(
      'orc',
      () => submit,
      () => true,
    )[0]!;
    expect(
      binding.run!({ [phase]: true, state: EditorState.create({ doc: 'instr 1' }) } as EditorView),
    ).toBe(true);
    expect(submit).not.toHaveBeenCalled();
  },
);

it.each([
  ['orc', 'Cmd-Enter'],
  ['orc', 'Ctrl-Enter'],
  ['sco', 'Cmd-Enter'],
  ['sco', 'Ctrl-Enter'],
] as const)('consumes %s %s on a blank line without submitting or editing', (mode, key) => {
  const submit = vi.fn();
  const dispatch = vi.fn();
  const reportUnavailable = vi.fn();
  const state = EditorState.create({ doc: '  \n', selection: { anchor: 1 } });
  const binding = createEvaluateCodeKeyBindings(
    mode,
    () => submit,
    () => true,
    reportUnavailable,
  ).find((binding) => binding.key === key)!;

  expect(binding.run!({ state, dispatch } as unknown as EditorView)).toBe(true);
  expect(submit).not.toHaveBeenCalled();
  expect(dispatch).not.toHaveBeenCalled();
  expect(reportUnavailable).not.toHaveBeenCalled();
});

it('makes Evaluate available with powered audio and reports one failed submission', async () => {
  const status: SharedPlaybackStatus = {
    sequence: '1',
    available: true,
    desired: 'renderOnPlay',
    effective: 'renderOnPlay',
    fence: {
      documentId: 'evaluation',
      sessionId: 7,
      documentRevision: 0,
      generation: '9',
      runToken: '0',
      appliedRevision: '0',
    },
    readiness: 'ready',
    transport: 'stopped',
    scoreParticipating: false,
    evaluationReady: true,
    tracks: [],
  };
  const evaluateCode = vi.fn(async () => ({
    ok: false,
    disposition: 'runtime-failure',
    message: 'Csound rejected the code.',
  }));
  const getSharedPlaybackStatus = vi.fn(async () => status);
  const report = vi.spyOn(toast, 'error').mockImplementation(() => 'evaluation-error');
  vi.stubGlobal('blueAPI', { getSharedPlaybackStatus, evaluateCode });

  const host = document.createElement('div');
  const root = createRoot(host);
  let evaluation: ReturnType<typeof useCodeEvaluation> | undefined;
  function Harness() {
    evaluation = useCodeEvaluation('orc', 'BlueLiveLiveCodeTab');
    return null;
  }
  const menuCommand = () =>
    createJavaBlueCsoundEditorMenuItems({
      showEvaluateCode: true,
      evaluateCodeEnabled: evaluation?.evaluateCodeEnabled,
    }).find(({ id }) => id === 'evaluate-code');
  try {
    expect(menuCommand()).toMatchObject({ disabled: true });
    await act(async () => root.render(<Harness />));
    expect(menuCommand()).toMatchObject({ disabled: false });
    expect(evaluateCode).not.toHaveBeenCalled();
    const original = '  instr 11\r\n  endin  ';
    await act(async () => evaluation?.onEvaluateCode(original));
    expect(evaluateCode).toHaveBeenCalledExactlyOnceWith({
      requestId: expect.any(Number),
      editorKind: 'orc',
      sourcePanelId: 'BlueLiveLiveCodeTab',
      text: original,
      fence: status.fence,
      ordinary: false,
    });
    expect(report).toHaveBeenCalledExactlyOnceWith('Csound rejected the code.');
  } finally {
    act(() => root.unmount());
    report.mockRestore();
    vi.unstubAllGlobals();
  }
});
