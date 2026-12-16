import React, { useCallback, useMemo, useRef, useState } from 'react';
import type { GenericInstrumentSnapshot } from '../../../../../shared/project-editor';
import SelectedCodeEditor from '../editors/SelectedCodeEditor';
import type { SelectedCodeEditorInput } from '../editors/editor-adapter-types';
import { toUdoCompletionDefinitions } from '../editors/udo-completion-scope';
import EmbeddedUdoPanel from './EmbeddedUdoPanel';
import type { SelectedInstrumentEditorProps } from './types';
import type { ProjectDocumentCommitMetadata } from '../../../../../shared/project-history';
import { cn } from '../../../../lib/cn';

type GenericTab = 'instrument' | 'udo' | 'globalOrc' | 'globalSco';

const GENERIC_TABS: Array<{ key: GenericTab; label: string }> = [
  { key: 'instrument', label: 'Instrument' },
  { key: 'udo', label: 'UDO' },
  { key: 'globalOrc', label: 'Global Orc' },
  { key: 'globalSco', label: 'Global Sco' },
];

function getTabValue(instrument: GenericInstrumentSnapshot, tab: GenericTab): string {
  switch (tab) {
    case 'instrument':
      return instrument.text;
    case 'udo':
      return '';
    case 'globalOrc':
      return instrument.globalOrc;
    case 'globalSco':
      return instrument.globalSco;
  }
}

export default function GenericInstrumentEditor({
  instrument,
  onInstrumentPatch,
  projectUdos,
  embeddedUdoTarget,
  onBodyInput,
  onApplyShortcut,
}: SelectedInstrumentEditorProps & {
  instrument: GenericInstrumentSnapshot;
  onBodyInput?: (input: SelectedCodeEditorInput | null) => void;
  onApplyShortcut?: (event: React.KeyboardEvent) => void;
}): React.ReactElement {
  const [activeTab, setActiveTab] = useState<GenericTab>('instrument');
  const instrumentInput = useRef<SelectedCodeEditorInput>(null);
  const globalOrcInput = useRef<SelectedCodeEditorInput>(null);
  const globalScoInput = useRef<SelectedCodeEditorInput>(null);

  const setInstrumentInput = useCallback(
    (input: SelectedCodeEditorInput | null) => {
      instrumentInput.current = input;
      onBodyInput?.(input);
    },
    [onBodyInput],
  );

  const contextUdos = useMemo(
    () => toUdoCompletionDefinitions(instrument.udolist ?? []),
    [instrument.udolist],
  );
  const projectUdoDefinitions = useMemo(
    () => toUdoCompletionDefinitions(projectUdos ?? []),
    [projectUdos],
  );
  const orchestraCompletionOptions = useMemo(
    () => ({ contextUdos, projectUdos: projectUdoDefinitions }),
    [contextUdos, projectUdoDefinitions],
  );

  return (
    <div className="flex h-full min-h-0 flex-col bg-blue-bg">
      <div
        className="flex items-center gap-1 border-b border-blue-border bg-app-surface-strong px-2"
        onKeyDownCapture={onApplyShortcut}
      >
        {GENERIC_TABS.map((tab) => (
          <button
            key={tab.key}
            type="button"
            className={cn(
              'border-b-2 px-3 py-2 text-role-body',
              activeTab === tab.key
                ? 'border-blue-accent text-gray-100'
                : 'border-transparent text-blue-muted hover:text-gray-100',
            )}
            onClick={() => setActiveTab(tab.key)}
          >
            {tab.label}
          </button>
        ))}
      </div>
      <div className="relative min-h-0 flex-1">
        {GENERIC_TABS.map((tab) => {
          const isActive = activeTab === tab.key;
          const input =
            tab.key === 'instrument'
              ? instrumentInput
              : tab.key === 'globalOrc'
                ? globalOrcInput
                : globalScoInput;
          return (
            <div
              key={tab.key}
              className={
                isActive ? 'relative h-full p-3' : 'pointer-events-none absolute inset-0 p-3'
              }
              onKeyDownCapture={
                isActive && onApplyShortcut
                  ? (event) => {
                      if (tab.key === 'udo' || input.current?.canUseShortcut())
                        onApplyShortcut(event);
                    }
                  : undefined
              }
              aria-hidden={!isActive}
              style={{ visibility: isActive ? 'visible' : 'hidden' }}
            >
              {tab.key === 'udo' ? (
                <EmbeddedUdoPanel
                  udolist={instrument.udolist ?? []}
                  projectUdos={projectUdos}
                  resetKey={instrument.assignmentId}
                  onInstrumentPatch={onInstrumentPatch}
                  libraryDropTarget={embeddedUdoTarget}
                />
              ) : (
                <SelectedCodeEditor
                  inputRef={tab.key === 'instrument' ? setInstrumentInput : input}
                  active={isActive}
                  value={getTabValue(instrument, tab.key)}
                  placeholder="Enter instrument Csound code"
                  ariaLabel={`${instrument.name || 'Generic Instrument'} ${tab.label} code editor`}
                  typingGroupingMs={500}
                  historyMetadata={{
                    fieldId: `instrument:${instrument.assignmentId}:${tab.key}`,
                    gestureId: `project-text:instrument:${instrument.assignmentId}:${tab.key}`,
                    label: `Edit ${tab.label}`,
                    phase: 'update',
                  }}
                  javaBlueCompletionOptions={
                    tab.key === 'globalSco' ? undefined : orchestraCompletionOptions
                  }
                  onChange={(nextValue, metadata?: ProjectDocumentCommitMetadata) => {
                    if (tab.key === 'instrument') {
                      void onInstrumentPatch({ text: nextValue }, metadata);
                    } else if (tab.key === 'globalOrc') {
                      void onInstrumentPatch({ globalOrc: nextValue }, metadata);
                    } else {
                      void onInstrumentPatch({ globalSco: nextValue }, metadata);
                    }
                  }}
                />
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
