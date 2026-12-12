import { useCallback } from 'react';
import { toast } from 'sonner';
import { codeEvaluationTarget } from '../../../../../shared/clip-playback';
import { useBlueLiveStore } from '../../../../stores/blue-live-store';
import { usePlaybackStore } from '../../../../stores/playback-store';

export function useCodeEvaluation(editorKind: 'orc' | 'sco', sourcePanelId: string) {
  const blueLive = useBlueLiveStore((s) => s.running);
  const target = usePlaybackStore((s) =>
    codeEvaluationTarget(blueLive, s.status === 'playing', s.sharedPlaybackStatus),
  );
  const onEvaluateCode = useCallback(
    (text: string) => {
      void window.blueAPI
        ?.evaluateCode({ editorKind, text, sourcePanelId })
        .then((result) => {
          if (!result.ok)
            toast.error(result.message || 'Csound could not evaluate the selected code.');
        })
        .catch((error: unknown) => toast.error(String(error)));
    },
    [editorKind, sourcePanelId],
  );
  return { evaluateCodeEnabled: target === 'blueLive' || target === 'realtime', onEvaluateCode };
}
