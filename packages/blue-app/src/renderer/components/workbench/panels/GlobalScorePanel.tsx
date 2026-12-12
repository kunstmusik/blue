import React from 'react';
import { useProjectStore } from '../../../stores/project-store';
import { useCodeEvaluation } from './editors/use-code-evaluation';
import SelectedCodeEditor from './editors/SelectedCodeEditor';

export default function GlobalScorePanel(): React.ReactElement {
  const loaded = useProjectStore((state) => state.loaded);
  const globalSco = useProjectStore((state) => state.globalSco);
  const updateGlobalSco = useProjectStore((state) => state.updateGlobalSco);
  const evaluation = useCodeEvaluation('sco', 'GlobalScoreTopComponent');

  if (!loaded) {
    return (
      <div className="flex h-full items-center justify-center text-app-text-muted text-role-body">
        No project loaded
      </div>
    );
  }

  return (
    <div className="h-full">
      <SelectedCodeEditor
        value={globalSco}
        placeholder="Enter global score code"
        ariaLabel="Global Score Csound editor"
        mode="sco"
        typingGroupingMs={500}
        historyMetadata={{
          fieldId: 'globalSco',
          gestureId: 'project-text:globalSco',
          label: 'Edit Global Score',
          phase: 'update',
        }}
        onChange={updateGlobalSco}
        {...evaluation}
      />
    </div>
  );
}
