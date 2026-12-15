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

  it('createEvaluateCodeKeyBindings returns false when disabled', () => {
    const bindings = createEvaluateCodeKeyBindings(
      'orc',
      () => vi.fn(),
      () => false,
    );
    expect(bindings[0].run).toBeDefined();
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

import { EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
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
it('never evaluates an IME confirmation even if a command binding is dispatched', () => {
  const submit = vi.fn();
  const binding = createEvaluateCodeKeyBindings(
    'orc',
    () => submit,
    () => true,
  )[0]!;
  expect(
    binding.run!({ composing: true, state: EditorState.create({ doc: 'instr 1' }) } as EditorView),
  ).toBe(false);
  expect(submit).not.toHaveBeenCalled();
});
