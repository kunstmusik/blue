import React, { useMemo, useRef, useState } from 'react';
import type {
  BlueSynthBuilderInstrumentSnapshot,
  InstrumentPatch,
} from '../../../../../../shared/project-editor';
import SelectedCodeEditor from '../../editors/SelectedCodeEditor';
import type { SelectedCodeEditorInput } from '../../editors/editor-adapter-types';
import { toUdoCompletionDefinitions } from '../../editors/udo-completion-scope';
import { createBsbReplacementKeys } from './bsb-completions';
import type { SelectedInstrumentEditorProps } from '../types';
import type { ProjectDocumentCommitMetadata } from '../../../../../../shared/project-history';
import { cn } from '../../../../../lib/cn';

type BsbCodeTab = 'instrumentText' | 'alwaysOnInstrumentText' | 'globalOrc' | 'globalSco';

const BSB_CODE_TABS: Array<{ key: BsbCodeTab; label: string }> = [
  { key: 'instrumentText', label: 'Instrument' },
  { key: 'alwaysOnInstrumentText', label: 'Always On' },
  { key: 'globalOrc', label: 'Global Orc' },
  { key: 'globalSco', label: 'Global Sco' },
];

export default function BSBCodeEditor({
  instrument,
  onInstrumentPatch,
  projectUdos,
  readOnly = false,
  toolbarEnd,
  onBodyInput,
  onApplyShortcut,
}: SelectedInstrumentEditorProps & {
  instrument: BlueSynthBuilderInstrumentSnapshot;
  readOnly?: boolean;
  toolbarEnd?: React.ReactNode;
  onBodyInput?: (input: SelectedCodeEditorInput | null) => void;
  onApplyShortcut?: (event: React.KeyboardEvent) => void;
}): React.ReactElement {
  const [activeTab, setActiveTab] = useState<BsbCodeTab>('instrumentText');
  const codeInputs = useRef<Partial<Record<BsbCodeTab, SelectedCodeEditorInput | null>>>({});
  const inputRefs = useMemo(
    () =>
      BSB_CODE_TABS.map(({ key }) => (input: SelectedCodeEditorInput | null) => {
        codeInputs.current[key] = input;
        if (key === 'instrumentText') onBodyInput?.(input);
      }),
    [onBodyInput],
  );
  const objectNamesSignature = instrument.objectNames.join('\u0000');
  const bsbReplacementKeys = useMemo(
    () => createBsbReplacementKeys(instrument.objectNames),
    [objectNamesSignature],
  );
  const orchestraCompletionOptions = useMemo(
    () => ({
      bsbReplacementKeys,
      contextUdos: toUdoCompletionDefinitions(instrument.udolist ?? []),
      projectUdos: toUdoCompletionDefinitions(projectUdos ?? []),
    }),
    [bsbReplacementKeys, instrument.udolist, projectUdos],
  );
  const scoreCompletionOptions = useMemo(() => ({ bsbReplacementKeys }), [bsbReplacementKeys]);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="relative min-h-0 flex-1">
        {BSB_CODE_TABS.map((tab, index) => {
          const isActive = activeTab === tab.key;
          return (
            <div
              key={tab.key}
              className={
                isActive ? 'relative h-full p-3' : 'pointer-events-none absolute inset-0 p-3'
              }
              aria-hidden={!isActive}
              style={{ visibility: isActive ? 'visible' : 'hidden' }}
              onKeyDownCapture={
                isActive && onApplyShortcut
                  ? (event) => {
                      if (codeInputs.current[tab.key]?.canUseShortcut()) onApplyShortcut(event);
                    }
                  : undefined
              }
            >
              <SelectedCodeEditor
                inputRef={onApplyShortcut ? inputRefs[index] : undefined}
                active={isActive}
                readOnly={readOnly}
                value={instrument[tab.key]}
                placeholder="Enter BlueSynthBuilder Csound code"
                ariaLabel={`${instrument.name || 'BlueSynthBuilder'} ${tab.label} code editor`}
                historyScope="project"
                typingGroupingMs={500}
                javaBlueCompletionOptions={
                  tab.key === 'globalSco' ? scoreCompletionOptions : orchestraCompletionOptions
                }
                historyMetadata={{
                  fieldId: `instrument:${instrument.assignmentId}:${tab.key}`,
                  gestureId: `project-text:instrument:${instrument.assignmentId}:${tab.key}`,
                  label: `Edit ${tab.label}`,
                  phase: 'update',
                }}
                onChange={(nextValue, metadata?: ProjectDocumentCommitMetadata) =>
                  void onInstrumentPatch({ [tab.key]: nextValue } as InstrumentPatch, metadata)
                }
              />
            </div>
          );
        })}
      </div>
      <div className="border-t border-blue-border bg-app-surface-strong px-2">
        <div className="flex flex-wrap items-center gap-1" onKeyDownCapture={onApplyShortcut}>
          {BSB_CODE_TABS.map((tab) => (
            <button
              key={tab.key}
              type="button"
              data-bsb-code-tab={tab.key}
              className={cn(
                'border-t-2 px-3 py-2 text-role-body',
                activeTab === tab.key
                  ? 'border-blue-accent text-gray-100'
                  : 'border-transparent text-blue-muted hover:text-gray-100',
              )}
              onClick={() => setActiveTab(tab.key)}
            >
              {tab.label}
            </button>
          ))}
          {toolbarEnd && <div className="ml-auto px-2">{toolbarEnd}</div>}
        </div>
      </div>
    </div>
  );
}
