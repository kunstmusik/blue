import { useCallback } from 'react';
import { usePanelErrorToast } from '../../PanelToasts';
import { codeEvaluationTarget } from '../../../../../shared/clip-playback';
import { useSharedPlaybackStatus } from '../../../../hooks/use-shared-playback';
import { usePlaybackStore } from '../../../../stores/playback-store';

let nextRequest = 0;
export function useCodeEvaluation(editorKind: 'orc' | 'sco', sourcePanelId: string) {
  const reportError = usePanelErrorToast();
  const shared = useSharedPlaybackStatus();
  const playing = usePlaybackStore((s) => s.status === 'playing');
  const target = codeEvaluationTarget(playing, shared);
  const onEvaluateCode = useCallback(
    (text: string) => {
      void window.blueAPI
        ?.evaluateCode({
          editorKind,
          text,
          sourcePanelId,
          requestId: ++nextRequest,
          fence: target === 'none' ? null : (shared?.fence ?? null),
          ordinary: target === 'realtime',
        })
        .then((result) => {
          if (!result.ok)
            reportError(result.message || 'Csound could not evaluate the selected code.');
        })
        .catch((error: unknown) =>
          reportError(error instanceof Error ? error.message : String(error)),
        );
    },
    [editorKind, reportError, sourcePanelId, shared, target],
  );
  return { evaluateCodeEnabled: target !== 'none', onEvaluateCode };
}
