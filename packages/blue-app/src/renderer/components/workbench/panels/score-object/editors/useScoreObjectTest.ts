import { useCallback, useRef, useState } from 'react';
import type { ScoreObjectEditorTargetSnapshot } from '../../../../../../shared/project-editor';
import { useProjectStore } from '../../../../../stores/project-store';

export interface ScoreObjectTestState {
  testing: boolean;
  testOutput: string | null;
  testError: string | null;
  runTest: () => Promise<void>;
  clearTestOutput: () => void;
  clearTestError: () => void;
}

export function useScoreObjectTest(
  target: ScoreObjectEditorTargetSnapshot,
  libraryEditorSessionId?: string,
  preparePreview?: () => Promise<void>,
): ScoreObjectTestState {
  const flushPendingPatches = useProjectStore((s) => s.flushPendingPatches);
  const inFlight = useRef(false);
  const [testing, setTesting] = useState(false);
  const [testOutput, setTestOutput] = useState<string | null>(null);
  const [testError, setTestError] = useState<string | null>(null);

  const runTest = useCallback(async () => {
    if (inFlight.current) return;
    inFlight.current = true;
    setTesting(true);
    setTestOutput(null);
    setTestError(null);
    try {
      await flushPendingPatches();
      await preparePreview?.();
      const result = await window.blueAPI.testScoreObject(
        libraryEditorSessionId ? { target, libraryEditorSessionId } : { target },
      );
      if (result.ok) {
        setTestOutput(result.output);
      } else {
        setTestError(result.error ?? 'Unknown error');
      }
    } catch (err) {
      setTestError(err instanceof Error ? err.message : String(err));
    } finally {
      inFlight.current = false;
      setTesting(false);
    }
  }, [flushPendingPatches, target, libraryEditorSessionId, preparePreview]);
  const clearTestOutput = useCallback(() => setTestOutput(null), []);
  const clearTestError = useCallback(() => setTestError(null), []);

  return {
    testing,
    testOutput,
    testError,
    runTest,
    clearTestOutput,
    clearTestError,
  };
}
