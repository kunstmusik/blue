import { BlueSynthBuilder } from '@blue/data';
import { EditorView } from '@codemirror/view';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vite-plus/test';
import { page } from 'vite-plus/test/browser';
import { createInstrumentSnapshot } from '../../shared/project-editor';
import BSBCodeEditor from '../components/workbench/panels/orchestra/bsb/BSBCodeEditor';

it('colors Blue calls, external UDOs and bound controls in the BSB Always On tab', async () => {
  const container = document.createElement('div');
  container.style.height = '530px';
  document.body.append(container);
  const root = createRoot(container);
  const bsb = createInstrumentSnapshot('1', new BlueSynthBuilder());
  if (bsb.type !== 'blueSynthBuilder') throw Error('Expected BSB');
  const alwaysOnInstrumentText = [
    'aL, aR blueMixerIn',
    'aL, aR rDXpm_fx aL, aR, <fxType1>, <fxParam1_1>, <fxParam2_1>',
    'aL, aR ProjectFx aL, aR, <unbound>',
    'blueMixerOut aL, aR',
    '; blueMixerOut aL, <fxType1>',
    '/*',
    'blueMixerOut aL, <fxType1>',
    '*/',
    'Smsg = "blueMixerIn <fxType1>"',
    'if kA < kB && kB > kC then',
    'endif',
  ].join('\n');
  const local = {
    name: 'rDXpm_fx',
    style: 'MODERN' as const,
    outTypes: 'a, a',
    inputArguments: 'aL:a, aR:a, kType:k, kOne:k, kTwo:k',
    inTypes: '',
    code: '',
    comments: '',
  };
  const project = {
    ...local,
    name: 'ProjectFx',
    style: 'CLASSIC' as const,
    outTypes: 'aa',
    inTypes: 'aak',
    inputArguments: '',
  };
  const render = (bound: boolean) =>
    act(async () => {
      root.render(
        <BSBCodeEditor
          instrument={{
            ...bsb,
            alwaysOnInstrumentText,
            objectNames: bound ? ['fxType1', 'fxParam1_1', 'fxParam2_1'] : [],
            udolist: bound ? [local] : [],
          }}
          projectUdos={bound ? [project] : []}
          onInstrumentPatch={vi.fn()}
          onOrchestraPatch={vi.fn()}
        />,
      );
    });
  try {
    await render(true);
    await page.getByRole('button', { name: 'Always On', exact: true }).click();
    const content = container.querySelector<HTMLElement>('[aria-hidden="false"] .cm-content')!;
    const view = EditorView.findFromDOM(content)!;
    const tokens = (cls: string) =>
      Array.from(content.querySelectorAll('.' + cls), (el) => el.textContent);
    await vi.waitFor(() =>
      expect(tokens('cm-csoundBuiltinOpcode')).toEqual(['blueMixerIn', 'blueMixerOut']),
    );
    expect(tokens('cm-csoundUserOpcode')).toEqual(['rDXpm_fx', 'ProjectFx']);
    expect(tokens('cm-blueReplacement')).toEqual(['<fxType1>', '<fxParam1_1>', '<fxParam2_1>']);
    const color = (cls: string) => getComputedStyle(content.querySelector('.' + cls)!).color;
    expect(
      new Set(
        [
          'cm-csoundBuiltinOpcode',
          'cm-csoundUserOpcode',
          'cm-blueReplacement',
          'cm-csoundOpcodeOutput',
        ].map(color),
      ).size,
    ).toBe(4);
    expect(view.state.doc.toString()).toBe(alwaysOnInstrumentText);
    view.dispatch({ selection: { anchor: 3 } });
    await render(false);
    expect(tokens('cm-csoundUserOpcode')).toEqual([]);
    expect(tokens('cm-blueReplacement')).toEqual([]);
    expect(tokens('cm-csoundBuiltinOpcode')).toEqual(['blueMixerIn', 'blueMixerOut']);
    expect(
      EditorView.findFromDOM(container.querySelector('[aria-hidden="false"] .cm-content')!),
    ).toBe(view);
    expect(view.state.selection.main.head).toBe(3);
  } finally {
    await act(async () => root.unmount());
    container.remove();
  }
});
