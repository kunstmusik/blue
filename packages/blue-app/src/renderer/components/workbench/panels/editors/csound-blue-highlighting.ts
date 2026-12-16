import { normalizeUdoCallableSignature } from '@blue/data';
import { syntaxTree } from '@codemirror/language';
import type { Extension, Range } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin } from '@codemirror/view';
import { analyzeCsoundSemanticLine } from '@kunstmusik/codemirror-lang-csound';
import type { JavaBlueCsoundCompletionOptions } from './editor-adapter-types';

// Reuse the language package's semantic theme for calls whose definitions
// live outside this CodeMirror document.
const mixerOpcodes = new Set(['blueMixerIn', 'blueMixerOut']);
const opcode = Decoration.mark({ class: 'cm-csoundOpcode cm-csoundBuiltinOpcode' });
const udo = Decoration.mark({ class: 'cm-csoundOpcode cm-csoundUserOpcode' });
const input = Decoration.mark({ class: 'cm-csoundOpcodeInput' });
const output = Decoration.mark({ class: 'cm-csoundOpcodeOutput' });
const replacement = Decoration.mark({ class: 'cm-blueReplacement' });
const replacementTheme = EditorView.baseTheme({
  '.cm-content .cm-blueReplacement, .cm-content .cm-blueReplacement *': { color: '#ffcb6b' },
});

export function blueOrchestraHighlighting(options: JavaBlueCsoundCompletionOptions): Extension {
  const keys = new Set(options.bsbReplacementKeys?.map(({ key }) => key));
  const userOpcodeSignatures = new Map<string, { outTypes: string; inTypes: string }[]>([
    ['blueMixerIn', [{ outTypes: '*', inTypes: '' }]],
    ['blueMixerOut', [{ outTypes: '', inTypes: '*' }]],
  ]);
  for (const def of [...(options.contextUdos ?? []), ...(options.projectUdos ?? [])]) {
    const name = def.name.trim();
    if (!name || mixerOpcodes.has(name)) continue;
    const signatures = userOpcodeSignatures.get(name) ?? [];
    const signature = normalizeUdoCallableSignature(def);
    signatures.push({
      outTypes: signature.outputTypes.join(''),
      inTypes: signature.inputTypes.join(''),
    });
    userOpcodeSignatures.set(name, signatures);
  }

  function marks(view: EditorView) {
    const { state } = view;
    const tree = syntaxTree(state);
    const ranges: Range<Decoration>[] = [];
    const inCode = (pos: number) => !/Comment|String/.test(tree.resolveInner(pos, 1).name);
    let lastLine = 0;
    for (const { from, to } of view.visibleRanges) {
      const end = state.doc.lineAt(to).number;
      for (let n = Math.max(lastLine + 1, state.doc.lineAt(from).number); n <= end; n++) {
        const line = state.doc.line(n);
        const replacements: Range<Decoration>[] = [];
        if (keys.size) {
          for (const match of line.text.matchAll(/<([^<>\s]+)>/g)) {
            const start = line.from + match.index;
            if (keys.has(match[1]!) && inCode(start)) {
              replacements.push(replacement.range(start, start + match[0].length));
            }
          }
          ranges.push(...replacements);
        }
        if (
          !line.text
            .match(/[\p{L}_][\p{L}\p{N}_]*/gu)
            ?.some((word) => userOpcodeSignatures.has(word))
        )
          continue;
        const spans = analyzeCsoundSemanticLine(line.text, {
          offset: line.from,
          userOpcodeSignatures,
        });
        if (!spans.some((span) => span.kind === 'userOpcode' && inCode(span.from))) continue;
        for (const { from, to, kind } of spans) {
          if (!inCode(from) || replacements.some((r) => from < r.to && to > r.from)) continue;
          if (kind === 'userOpcode') {
            const mark = mixerOpcodes.has(state.sliceDoc(from, to)) ? opcode : udo;
            ranges.push(mark.range(from, to));
          } else if (kind === 'input' || kind === 'output') {
            ranges.push((kind === 'input' ? input : output).range(from, to));
          }
        }
      }
      lastLine = end;
    }
    return Decoration.set(ranges, true);
  }

  return [
    replacementTheme,
    ViewPlugin.define(
      (view) => ({
        decorations: marks(view),
        update(update) {
          if (
            update.docChanged ||
            update.viewportChanged ||
            syntaxTree(update.startState) !== syntaxTree(update.state)
          )
            this.decorations = marks(update.view);
        },
      }),
      { decorations: (value) => value.decorations },
    ),
  ];
}
