import { getClipPlaybackTempo, readAudioClipScoreTempo, TempoMap, TimeContext } from '@blue/data';
import type { BlueData } from '@blue/data';
import type { ScoreObjectEditorTargetSnapshot } from './contract';

/** Resolve the clock that determines audible AudioClip durations when the project map is disabled. */
export function resolveAudioClipTimeContext(
  data: BlueData,
  ownerKind: ScoreObjectEditorTargetSnapshot['ownerKind'],
): TimeContext {
  const context = data.getScore().getTimeContext();
  if (context.getTempoMap().isEnabled()) return context;

  let clock: TempoMap | undefined;
  if (ownerKind === 'timeline') {
    const authored = readAudioClipScoreTempo(data.getGlobalOrcSco().getGlobalSco());
    if (authored?.statement) clock = authored.clock;
  } else if (ownerKind === 'clips') {
    try {
      const bpm = getClipPlaybackTempo(data);
      if (bpm !== 60) {
        clock = new TempoMap();
        clock.setTempo(bpm);
        clock.setEnabled(true);
      }
    } catch {
      // The launcher reports unsupported clocks. Those projects remain editable.
    }
  }
  if (!clock) return context;
  const playback = new TimeContext(context);
  playback.setTempoMap(clock);
  return playback;
}
