import React from 'react';
import { useProjectStore } from '../../../../stores/project-store';
import { useCodeEvaluation } from '../editors/use-code-evaluation';
import SelectedCodeEditor from '../editors/SelectedCodeEditor';
import type { ProjectDocumentCommitMetadata } from '../../../../../shared/project-history';

export default function LiveCodeTab(): React.ReactElement {
  const loaded = useProjectStore((state) => state.loaded);
  const blueLive = useProjectStore((state) => state.blueLive);
  const applyBlueLivePatch = useProjectStore((state) => state.applyBlueLivePatch);
  const evaluation = useCodeEvaluation('orc', 'BlueLiveLiveCodeTab');

  if (!loaded || !blueLive) {
    return (
      <div style={{ color: 'var(--color-app-text-muted)', padding: '12px' }}>
        No project loaded.
      </div>
    );
  }

  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100%', gap: '4px' }}>
      <div
        style={{
          fontSize: 'var(--text-role-callout)',
          lineHeight: 'var(--text-role-callout--line-height)',
          color: 'var(--color-app-text-muted)',
        }}
      >
        To evaluate orchestra text in Live Code, stop any Score or Clips playback and start Blue
        Live.
      </div>
      <div style={{ flex: 1, minHeight: '240px' }}>
        <SelectedCodeEditor
          value={blueLive.liveCodeText}
          placeholder="Enter Blue Live orchestra code"
          ariaLabel="Blue Live code editor"
          mode="orc"
          typingGroupingMs={500}
          historyMetadata={{
            fieldId: 'blueLive:liveCodeText',
            gestureId: 'project-text:blueLive:liveCodeText',
            label: 'Edit Blue Live Code',
            phase: 'update',
          }}
          onChange={(text, metadata?: ProjectDocumentCommitMetadata) =>
            applyBlueLivePatch({ type: 'updateLiveCodeText', text }, metadata)
          }
          {...evaluation}
        />
      </div>
      <div
        style={{
          fontSize: 'var(--text-role-callout)',
          lineHeight: 'var(--text-role-callout--line-height)',
          color: 'var(--color-app-text-subtle)',
        }}
      >
        Shortcut: Cmd/Ctrl-Enter evaluates the current line or enclosing block.
      </div>
    </div>
  );
}
