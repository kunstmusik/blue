import React, { useCallback, useState } from 'react';
import ScoreObjectErrorDialog from './ScoreObjectErrorDialog';

export default function JythonRuntimeStatusIndicator(): React.ReactElement {
  const [runtimeError, setRuntimeError] = useState<string | null>(null);
  const [reinitializing, setReinitializing] = useState(false);

  const handleReinitialize = useCallback(async () => {
    if (reinitializing) return;
    if (!window.blueAPI?.reinitializeJythonRuntime) {
      setRuntimeError('Jython runtime controls are unavailable in this build.');
      return;
    }

    setReinitializing(true);
    setRuntimeError(null);
    try {
      const result = await window.blueAPI.reinitializeJythonRuntime();
      if (!result.ok) {
        setRuntimeError(result.error ?? 'Failed to reinitialize Jython runtime.');
      }
    } catch (err) {
      setRuntimeError(err instanceof Error ? err.message : String(err));
    } finally {
      setReinitializing(false);
    }
  }, [reinitializing]);

  return (
    <>
      <button
        type="button"
        className="rounded border border-blue-border px-2 py-0.5 text-role-body text-gray-300 hover:border-blue-accent aria-disabled:opacity-50"
        aria-disabled={reinitializing}
        onClick={() => {
          void handleReinitialize();
        }}
        title="Reinitialize the project Jython runtime"
      >
        {reinitializing ? 'Reinitializing...' : 'Reinitialize Jython'}
      </button>
      <ScoreObjectErrorDialog
        error={runtimeError}
        title="Jython runtime error"
        onClose={() => setRuntimeError(null)}
      />
    </>
  );
}
