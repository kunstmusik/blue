import React, { useCallback, useEffect, useState } from 'react';
import { Play } from 'lucide-react';
import { cn } from '../../../../lib/cn';

import type { UdoDefinitionSnapshot } from '../../../../../shared/project-editor';
import type { ProjectDocumentCommitMetadata } from '../../../../../shared/project-history';
import SelectedCodeEditor from '../editors/SelectedCodeEditor';
import type { JavaBlueCsoundCompletionOptions } from '../editors/editor-adapter-types';
import { AppSelect } from '../../../AppSelect';

interface UdoEditorProps {
  readOnly?: boolean;
  udo: UdoDefinitionSnapshot | null;
  onUpdateUdo: (
    patch: Partial<UdoDefinitionSnapshot>,
    metadata?: ProjectDocumentCommitMetadata,
  ) => void;
  onConvertStyle: (style: 'CLASSIC' | 'MODERN') => void;
  onTestOpcode: () => void;
  /**
   * Completion scope for the UDO code body. Callers supply context-owned UDOs
   * (siblings plus self where recursion is intentional) and, for project hosts,
   * the project-global UDOs. Standalone library UDO editors omit this.
   */
  javaBlueCompletionOptions?: JavaBlueCsoundCompletionOptions;
  historyScope?: 'project' | 'draft' | 'none';
}

type EditorTab = 'code' | 'comments';

export default function UdoEditor({
  udo,
  onUpdateUdo,
  onConvertStyle,
  onTestOpcode,
  javaBlueCompletionOptions,
  historyScope = 'project',
  readOnly = false,
}: UdoEditorProps): React.ReactElement {
  const [activeTab, setActiveTab] = useState<EditorTab>('code');
  const [localCode, setLocalCode] = useState('');
  const [localComments, setLocalComments] = useState('');

  useEffect(() => {
    if (!udo) {
      setLocalCode('');
      setLocalComments('');
      return;
    }

    setLocalCode(udo.code);
    setLocalComments(udo.comments);
  }, [udo]);

  const handleNameChange = useCallback(
    (event: React.ChangeEvent<HTMLInputElement>) => {
      onUpdateUdo({ name: event.target.value });
    },
    [onUpdateUdo],
  );

  const handleStyleChange = useCallback(
    (value: string) => {
      onConvertStyle(value as 'CLASSIC' | 'MODERN');
    },
    [onConvertStyle],
  );

  const handleOutTypesChange = useCallback(
    (event: React.ChangeEvent<HTMLInputElement>) => {
      onUpdateUdo({ outTypes: event.target.value });
    },
    [onUpdateUdo],
  );

  const handleInTypesChange = useCallback(
    (event: React.ChangeEvent<HTMLInputElement>) => {
      onUpdateUdo({ inTypes: event.target.value });
    },
    [onUpdateUdo],
  );

  const handleInputArgumentsChange = useCallback(
    (event: React.ChangeEvent<HTMLInputElement>) => {
      onUpdateUdo({ inputArguments: event.target.value });
    },
    [onUpdateUdo],
  );

  const handleCodeChange = useCallback(
    (code: string, metadata?: ProjectDocumentCommitMetadata) => {
      setLocalCode(code);
      onUpdateUdo({ code }, metadata);
    },
    [onUpdateUdo],
  );

  const handleCommentsChange = useCallback(
    (comments: string, metadata?: ProjectDocumentCommitMetadata) => {
      setLocalComments(comments);
      onUpdateUdo({ comments }, metadata);
    },
    [onUpdateUdo],
  );

  if (!udo) {
    return (
      <div className="flex h-full items-center justify-center bg-app-input text-role-body text-app-text-muted">
        Select a single UDO to edit its properties.
      </div>
    );
  }

  const isModern = udo.style === 'MODERN';

  return (
    <div className="flex h-full flex-col bg-app-input text-app-text">
      <div className="border-b border-app-border bg-app-surface-strong px-3 py-2">
        <div className="flex items-end gap-3">
          <div className="flex-1">
            <label className="mb-1 block text-role-body uppercase tracking-wider text-app-text-subtle">
              Opcode Name
            </label>
            <input
              type="text"
              readOnly={readOnly}
              value={udo.name}
              onChange={handleNameChange}
              className="w-full rounded border border-app-border bg-app-input px-2 py-1 text-role-body text-app-text-strong focus:border-app-accent focus:outline-none"
            />
          </div>
          <div className="w-32">
            <label className="mb-1 block text-role-body uppercase tracking-wider text-app-text-subtle">
              Style
            </label>
            <AppSelect
              disabled={readOnly}
              value={udo.style}
              onValueChange={handleStyleChange}
              options={[
                { value: 'CLASSIC', label: 'Classic' },
                { value: 'MODERN', label: 'Modern' },
              ]}
              className="w-full rounded border border-app-border bg-app-input px-2 py-1 text-role-body text-app-text-strong focus:border-app-accent focus:outline-none"
            />
          </div>
          <button
            type="button"
            onClick={onTestOpcode}
            className="flex items-center gap-1 rounded bg-app-accent px-3 py-1 text-role-body font-medium text-app-accent-foreground hover:bg-app-accent-hover"
          >
            <Play size={12} />
            Test Opcode
          </button>
        </div>

        <div className="mt-3 flex gap-3">
          <div className="flex-1">
            <label className="mb-1 block text-role-body uppercase tracking-wider text-app-text-subtle">
              Out Types
            </label>
            <input
              type="text"
              readOnly={readOnly}
              value={udo.outTypes}
              onChange={handleOutTypesChange}
              placeholder="e.g., k, a"
              className="w-full rounded border border-app-border bg-app-input px-2 py-1 text-role-body text-app-text-strong focus:border-app-accent focus:outline-none"
            />
          </div>
          {isModern ? (
            <div className="flex-1">
              <label className="mb-1 block text-role-body uppercase tracking-wider text-app-text-subtle">
                Input Arguments
              </label>
              <input
                type="text"
                readOnly={readOnly}
                value={udo.inputArguments}
                onChange={handleInputArgumentsChange}
                placeholder="e.g., kfreq, kamp"
                className="w-full rounded border border-app-border bg-app-input px-2 py-1 text-role-body text-app-text-strong focus:border-app-accent focus:outline-none"
              />
            </div>
          ) : (
            <div className="flex-1">
              <label className="mb-1 block text-role-body uppercase tracking-wider text-app-text-subtle">
                In Types
              </label>
              <input
                type="text"
                readOnly={readOnly}
                value={udo.inTypes}
                onChange={handleInTypesChange}
                placeholder="e.g., k, k"
                className="w-full rounded border border-app-border bg-app-input px-2 py-1 text-role-body text-app-text-strong focus:border-app-accent focus:outline-none"
              />
            </div>
          )}
        </div>
      </div>

      <div className="border-b border-app-border bg-app-surface-strong px-2">
        <div className="flex">
          <button
            type="button"
            onClick={() => setActiveTab('code')}
            className={cn(
              'border-b-2 px-3 py-2 text-role-body',
              activeTab === 'code'
                ? 'border-app-accent text-app-text-strong'
                : 'border-transparent text-app-text-muted hover:text-app-text-strong',
            )}
          >
            Code
          </button>
          <button
            type="button"
            onClick={() => setActiveTab('comments')}
            className={cn(
              'border-b-2 px-3 py-2 text-role-body',
              activeTab === 'comments'
                ? 'border-app-accent text-app-text-strong'
                : 'border-transparent text-app-text-muted hover:text-app-text-strong',
            )}
          >
            Comments
          </button>
        </div>
      </div>

      <div className="min-h-0 flex-1">
        {activeTab === 'code' ? (
          <SelectedCodeEditor
            readOnly={readOnly}
            value={localCode}
            onChange={handleCodeChange}
            ariaLabel="UDO code editor"
            mode="orc"
            javaBlueCompletionOptions={javaBlueCompletionOptions}
            historyScope={historyScope}
            typingGroupingMs={historyScope === 'project' ? 500 : 0}
            historyMetadata={
              historyScope === 'project'
                ? {
                    fieldId: `udo:${udo.name}:code`,
                    gestureId: `project-text:udo:${udo.name}:code`,
                    label: 'Edit UDO Code',
                    phase: 'update',
                  }
                : undefined
            }
          />
        ) : (
          <SelectedCodeEditor
            readOnly={readOnly}
            value={localComments}
            onChange={handleCommentsChange}
            ariaLabel="UDO comments editor"
            mode="text"
            placeholder="Add comments about this UDO..."
            historyScope={historyScope}
            typingGroupingMs={historyScope === 'project' ? 500 : 0}
            historyMetadata={
              historyScope === 'project'
                ? {
                    fieldId: `udo:${udo.name}:comments`,
                    gestureId: `project-text:udo:${udo.name}:comments`,
                    label: 'Edit UDO Comments',
                    phase: 'update',
                  }
                : undefined
            }
          />
        )}
      </div>
    </div>
  );
}
