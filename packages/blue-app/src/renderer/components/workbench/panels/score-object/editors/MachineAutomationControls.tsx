import { clamp } from '@blue/data';
import { useCallback, useRef, type ComponentProps } from 'react';
import type {
  BsbInterfacePatch,
  ScoreObjectEditorDocumentSnapshot,
} from '../../../../../../shared/project-editor';
import type { ProjectDocumentCommitMetadata } from '../../../../../../shared/project-history';
import { useProjectStore } from '../../../../../stores/project-store';
import { usePlaybackStore } from '../../../../../stores/playback-store';
import { beatsToSeconds } from '../../../../../time/time-unit-logic';
import { useLiveTimePointerBeats } from '../../score/use-live-time-pointer-beats';
import BSBInterfaceEditor from '../../orchestra/bsb/BSBInterfaceEditor';
import { SoundAutomationPanel } from './SoundAutomationPanel';

interface MachineAutomationClockProps {
  document: ScoreObjectEditorDocumentSnapshot;
  librarySessionId?: string;
}

function useMachineAutomationClock({ document, librarySessionId }: MachineAutomationClockProps) {
  const { target, shared, timeContext } = document;
  const documentId = useProjectStore((s) => s.documentId);
  const sessionId = useProjectStore((s) => s.sessionId);
  const renderStartBeat = useProjectStore((s) => s.transport.renderStartTime);
  const hasTimelineRange = Boolean(
    !librarySessionId &&
    target.ownerKind === 'timeline' &&
    !target.location?.containerPath.length &&
    !target.sourceInstanceLocation &&
    !target.patternSource,
  );
  const followsPlayback = usePlaybackStore((state) => {
    const status = state.sharedPlaybackStatus;
    const audition = status?.audition?.sounding;
    const sameProject =
      status?.fence?.documentId === documentId && status?.fence?.sessionId === sessionId;
    if (audition && sameProject) {
      const selection = audition.target;
      return (
        ('timelineIds' in selection &&
          hasTimelineRange &&
          selection.timelineIds.includes(target.selectionId)) ||
        ('librarySessionId' in selection &&
          Boolean(librarySessionId && librarySessionId === selection.librarySessionId))
      );
    }
    if (!hasTimelineRange || state.isAuditioning) return false;
    if (!status) return true;
    if (!sameProject || status.readiness !== 'ready') return false;
    const track = target.location?.trackId;
    return (
      status.scoreParticipating &&
      (!track || status.tracks.find((item) => item.trackId === track)?.source === 'score')
    );
  });
  const beat = useLiveTimePointerBeats(followsPlayback ? undefined : null);
  // A standalone library editor has no project clock until its own audition starts.
  if (!hasTimelineRange && beat === null) return { cursorPhase: null, editPhase: 0 };
  const seconds = (value: number) => (timeContext ? beatsToSeconds(value, timeContext) : value);
  // A standalone library preview is rebased to beat zero in its temporary Score.
  const origin = librarySessionId ? 0 : shared.startTime.value;
  const start = seconds(origin);
  const end = seconds(origin + shared.subjectiveDuration.value);
  const duration = end - start;
  if (!(duration > 0)) return { cursorPhase: null, editPhase: 0 };
  const phase = (positionBeat: number) => (seconds(positionBeat) - start) / duration;
  const position = beat === null ? null : phase(beat);
  const cursorPhase = position !== null && position >= 0 && position <= 1 ? position : null;
  return {
    cursorPhase,
    editPhase: clamp(position ?? (hasTimelineRange ? phase(renderStartBeat) : 0), 0, 1),
  };
}

function isPerformanceValuePatch(patch: BsbInterfacePatch) {
  return (
    patch.type === 'updateSliderBankValue' ||
    (patch.type === 'updateWidgetProperties' &&
      Object.keys(patch.properties).length > 0 &&
      Object.keys(patch.properties).every((key) =>
        ['value', 'xValue', 'yValue', 'selected', 'selectedIndex'].includes(key),
      ))
  );
}

export function MachineInterface({
  document,
  librarySessionId,
  instrument,
  onBsbInterfacePatch,
}: MachineAutomationClockProps & {
  instrument: ComponentProps<typeof BSBInterfaceEditor>['instrument'];
  onBsbInterfacePatch: (
    patch: BsbInterfacePatch,
    metadata?: ProjectDocumentCommitMetadata,
    automationPhase?: number,
  ) => void;
}) {
  const { editPhase } = useMachineAutomationClock({ document, librarySessionId });
  const gesture = useRef<{ id: string; phase: number }>(null);
  const phaseRef = useRef(editPhase);
  phaseRef.current = editPhase;
  const enabled = instrument.automationParameters?.some((p) => p.automationEnabled);

  const onInstrumentPatch = useCallback<
    ComponentProps<typeof BSBInterfaceEditor>['onInstrumentPatch']
  >(
    (update, metadata) => {
      const patch = update.bsbInterface;
      if (!patch) return;
      if (!enabled || instrument.editEnabled || !isPerformanceValuePatch(patch)) {
        onBsbInterfacePatch(patch, metadata);
        return;
      }
      const id = metadata?.gestureId;
      let phase = phaseRef.current;
      if (id) {
        if (gesture.current?.id !== id) gesture.current = { id, phase };
        phase = gesture.current.phase;
        if (metadata.phase === 'end' || metadata.phase === 'cancel') gesture.current = null;
      }
      onBsbInterfacePatch(patch, metadata, phase);
    },
    [enabled, instrument.editEnabled, onBsbInterfacePatch],
  );

  return (
    <BSBInterfaceEditor
      instrument={instrument}
      automationPosition={editPhase}
      onInstrumentPatch={onInstrumentPatch}
    />
  );
}

export function MachineAutomationEnvelope({
  document,
  librarySessionId,
  ...props
}: MachineAutomationClockProps &
  Omit<
    ComponentProps<typeof SoundAutomationPanel>,
    'startTimeBeats' | 'durationBeats' | 'cursorPhase'
  >) {
  const { cursorPhase } = useMachineAutomationClock({ document, librarySessionId });
  return (
    <SoundAutomationPanel
      {...props}
      startTimeBeats={librarySessionId ? 0 : document.shared.startTime.value}
      durationBeats={document.shared.subjectiveDuration.value}
      cursorPhase={cursorPhase}
    />
  );
}
