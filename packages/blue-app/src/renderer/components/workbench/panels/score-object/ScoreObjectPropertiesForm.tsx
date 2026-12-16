import type { ProjectDocumentCommitMetadata } from '../../../../../shared/project-history';
import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type {
  NoteProcessorChainSnapshot,
  ScoreObjectEditorDocumentSnapshot,
  ScorePatch,
} from '../../../../../shared/project-editor';
import {
  BLUE_INSPECTOR_FIELD_LABEL_CLASS,
  BLUE_INSPECTOR_INPUT_CLASS,
  BLUE_INSPECTOR_ROW_CLASS,
  BLUE_INSPECTOR_VALUE_TEXT_CLASS,
} from '../shared/compactFieldStyles';
import { useProjectInputSettlement } from '../../../../hooks/use-project-input-settlement';
import TimeUnitEditor from './TimeUnitEditor';
import NoteProcessorChainEditor from './note-processors/NoteProcessorChainEditor';
import ColorPickerButton from '../../../ColorPicker';
import { AppSelect } from '../../../AppSelect';
import {
  buildValidatedBoundedAudioClipDurationBeatsEdit,
  buildValidatedBoundedAudioClipDurationSecondsEdit,
  formatForBase,
  getAllowedAudioClipDurationTimeBases,
  secondsToBeats,
} from '../../../../time/time-unit-logic';

interface ScoreObjectPropertiesFormProps {
  document: ScoreObjectEditorDocumentSnapshot;
  onPatch: (patch: ScorePatch, metadata?: ProjectDocumentCommitMetadata) => void;
}

function FieldRow({
  label,
  children,
}: {
  label: string;
  children: React.ReactNode;
}): React.ReactElement {
  return (
    <div className={BLUE_INSPECTOR_ROW_CLASS}>
      <label className={BLUE_INSPECTOR_FIELD_LABEL_CLASS}>{label}</label>
      <div className="flex-1 min-w-0">{children}</div>
    </div>
  );
}

const INPUT_CLASS = BLUE_INSPECTOR_INPUT_CLASS;

function CommitTextInput({
  value,
  onCommit,
  settleProjectEdit = false,
}: {
  value: string;
  onCommit: (v: string) => void;
  settleProjectEdit?: boolean;
}): React.ReactElement {
  const inputRef = useRef<HTMLInputElement>(null);
  const lastCommitted = useRef(value);
  const latestDraft = useRef(value);
  const [draft, setDraft] = useState(value);
  const composing = useRef(false);
  const updateDraft = useCallback((text: string) => {
    latestDraft.current = text;
    setDraft(text);
  }, []);

  useLayoutEffect(() => {
    updateDraft(value);
    lastCommitted.current = value;
  }, [updateDraft, value]);

  const commit = useCallback(() => {
    const text = latestDraft.current;
    if (text === lastCommitted.current || (settleProjectEdit && composing.current)) return;
    lastCommitted.current = text;
    onCommit(text);
  }, [onCommit, settleProjectEdit]);
  useProjectInputSettlement(inputRef, commit, settleProjectEdit);

  return (
    <input
      ref={inputRef}
      type="text"
      aria-label="Name"
      className={INPUT_CLASS}
      value={draft}
      data-history-scope={settleProjectEdit ? 'project' : undefined}
      onChange={(e) => updateDraft(e.target.value)}
      onCompositionStart={() => {
        composing.current = true;
      }}
      onCompositionEnd={(e) => {
        composing.current = false;
        if (settleProjectEdit) updateDraft(e.currentTarget.value);
      }}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.nativeEvent.isComposing) return;
        if (e.key === 'Enter') {
          if (settleProjectEdit) e.preventDefault();
          commit();
        }
        if (settleProjectEdit && e.key === 'Escape') {
          e.preventDefault();
          e.stopPropagation();
          updateDraft(lastCommitted.current);
        }
      }}
    />
  );
}

function ColorSwatch({
  color,
  projectEdit,
  onChange,
}: {
  color: number;
  projectEdit: boolean;
  onChange: (v: number) => void;
}): React.ReactElement {
  const hex = `#${(color >>> 0).toString(16).padStart(8, '0').slice(2)}`;
  return (
    <div className="flex items-center gap-2">
      <ColorPickerButton
        value={hex}
        projectEdit={projectEdit}
        ariaLabel="Score object color"
        title="Score object color"
        className="h-6 w-6 rounded border border-blue-border"
        onChange={(hexVal) => {
          const r = parseInt(hexVal.slice(1, 3), 16);
          const g = parseInt(hexVal.slice(3, 5), 16);
          const b = parseInt(hexVal.slice(5, 7), 16);
          onChange((0xff000000 | (r << 16) | (g << 8) | b) >>> 0);
        }}
      />
      <span className="text-role-body text-app-text">{hex}</span>
    </div>
  );
}

function SelectInput({
  value,
  options,
  onChange,
  disabled,
}: {
  value: string;
  options: Array<{ value: string; label: string }>;
  onChange: (v: string) => void;
  disabled?: boolean;
}): React.ReactElement {
  return (
    <AppSelect
      className={BLUE_INSPECTOR_INPUT_CLASS}
      value={value}
      disabled={disabled}
      onValueChange={onChange}
      options={options}
    />
  );
}

const TIME_BEHAVIOR_OPTIONS = [
  { value: 'SCALE', label: 'Scale' },
  { value: 'REPEAT', label: 'Repeat' },
  { value: 'REPEAT_CLASSIC', label: 'Repeat (Classic)' },
  { value: 'NONE', label: 'None' },
];

function isRepeatBehavior(tb: string | undefined): boolean {
  return tb === 'REPEAT' || tb === 'REPEAT_CLASSIC';
}

export default function ScoreObjectPropertiesForm({
  document,
  onPatch,
}: ScoreObjectPropertiesFormProps): React.ReactElement {
  const shared = document.shared;
  const target = document.target;
  const timeCtx = document.timeContext;
  const tb = shared.timeBehavior;
  const isRepeat = isRepeatBehavior(tb);
  const hasRepeatPoint = shared.repeatPoint !== null && shared.repeatPoint !== undefined;
  const repeatPointEnabled = isRepeat && hasRepeatPoint;
  const [namedChainNames, setNamedChainNames] = useState<string[]>([]);

  useEffect(() => {
    let cancelled = false;
    if (typeof window === 'undefined' || !window.blueAPI?.getNamedChainNames) {
      return () => {};
    }
    window.blueAPI
      .getNamedChainNames()
      .then((names) => {
        if (!cancelled) {
          setNamedChainNames(names);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, []);

  const audioClipEditor = document.editor.kind === 'audioClip' ? document.editor : null;
  const handleNameCommit = useCallback(
    (name: string) => {
      onPatch(
        { type: 'updateSharedProperties', target, patch: { name } },
        audioClipEditor ? { label: 'Rename Audio Clip', phase: 'single' } : undefined,
      );
    },
    [audioClipEditor, target, onPatch],
  );

  const handleStartTimeCommit = useCallback(
    (value: number, timeBase: string) => {
      onPatch(
        {
          type: 'updateSharedProperties',
          target,
          patch: { startTime: { value, timeBase } },
        },
        audioClipEditor ? { label: 'Edit Audio Clip Start Time' } : undefined,
      );
    },
    [audioClipEditor, target, onPatch],
  );

  const audioExcerpt = audioClipEditor?.excerpt;
  const audioPlaybackClock = useMemo(
    () =>
      audioClipEditor?.playbackTempoPoints
        ? { ...timeCtx, tempoEnabled: true, tempoPoints: audioClipEditor.playbackTempoPoints }
        : timeCtx,
    [audioClipEditor?.playbackTempoPoints, timeCtx],
  );

  const handleDurationCommit = useCallback(
    (value: number, timeBase: string): string | void => {
      if (audioClipEditor && audioExcerpt) {
        const result = buildValidatedBoundedAudioClipDurationBeatsEdit({
          beats: value,
          startBeat: shared.startTime.value,
          fileStartTime: audioClipEditor.fileStartTime,
          sourceEndSeconds: audioExcerpt.endSeconds,
          audioDuration: audioClipEditor.audioDuration,
          reverse: audioClipEditor.reverse,
          sourceBpm: audioExcerpt.sourceBpm,
          fadeIn: audioClipEditor.fadeIn,
          fadeOut: audioClipEditor.fadeOut,
          playbackClock: audioPlaybackClock,
        });
        if (result.error) return result.error;
        if (result.edit) {
          onPatch(
            {
              type: 'editAudioClipTiming',
              target,
              edit: result.edit,
            },
            { label: 'Trim Audio Clip' },
          );
        }
        return;
      }
      let nextValue = value;
      if (audioClipEditor && !audioClipEditor.looping && audioClipEditor.audioDuration > 0) {
        const availableDurationBeats = secondsToBeats(
          Math.max(0, audioClipEditor.audioDuration - audioClipEditor.fileStartTime),
          timeCtx,
        );
        nextValue = Math.max(0.0001, Math.min(value, availableDurationBeats));
      }
      onPatch(
        {
          type: 'updateSharedProperties',
          target,
          patch: { subjectiveDuration: { value: nextValue, timeBase } },
        },
        audioClipEditor ? { label: 'Edit Audio Clip Duration' } : undefined,
      );
    },
    [
      audioClipEditor,
      audioExcerpt,
      audioPlaybackClock,
      target,
      shared.startTime.value,
      timeCtx,
      onPatch,
    ],
  );

  const handleColorChange = useCallback(
    (backgroundColor: number) => {
      onPatch(
        {
          type: 'updateSharedProperties',
          target,
          patch: { backgroundColor },
        },
        audioClipEditor ? { label: 'Change Audio Clip Color', phase: 'single' } : undefined,
      );
    },
    [audioClipEditor, target, onPatch],
  );

  const handleTimeBehaviorChange = useCallback(
    (timeBehavior: string) => {
      onPatch({
        type: 'updateSoundObjectBehavior',
        target,
        patch: { timeBehavior },
      });
    },
    [target, onPatch],
  );

  const handleUseRepeatPointChange = useCallback(
    (checked: boolean) => {
      if (checked) {
        onPatch({
          type: 'updateSoundObjectBehavior',
          target,
          patch: {
            repeatPoint: {
              value: shared.subjectiveDuration.value,
              timeBase: shared.subjectiveDuration.timeBase,
            },
          },
        });
      } else {
        onPatch({
          type: 'updateSoundObjectBehavior',
          target,
          patch: { repeatPoint: null },
        });
      }
    },
    [target, onPatch, shared.subjectiveDuration.timeBase, shared.subjectiveDuration.value],
  );

  const handleRepeatPointCommit = useCallback(
    (value: number, timeBase: string) => {
      onPatch({
        type: 'updateSoundObjectBehavior',
        target,
        patch: { repeatPoint: value <= 0 ? null : { value, timeBase } },
      });
    },
    [target, onPatch],
  );

  const handleImportNamedChain = useCallback(
    async (name: string): Promise<NoteProcessorChainSnapshot | null> => {
      if (!window.blueAPI?.getNamedChain) {
        return null;
      }
      try {
        return await window.blueAPI.getNamedChain(name);
      } catch {
        return null;
      }
    },
    [],
  );

  const handleSaveNamedChain = useCallback(
    (name: string, chain: NoteProcessorChainSnapshot): void => {
      onPatch({
        type: 'saveNamedNoteProcessorChain',
        name,
        chain,
      });
      setNamedChainNames((prev) => (prev.includes(name) ? prev : [...prev, name]));
    },
    [onPatch],
  );

  const machineLocalControls =
    document.editor.kind === 'machine' && target.selectedObjectType !== 'Instance'
      ? document.editor.outputMode !== 'AUDIO'
      : null;
  const showSoundObjectFields =
    target.editorObjectType !== 'AudioFile' &&
    tb !== undefined &&
    (machineLocalControls ?? target.supportsTimeBehavior);

  const audioAllowedTimeBases = audioClipEditor
    ? getAllowedAudioClipDurationTimeBases(audioExcerpt?.mode)
    : undefined;
  const audioExactSeconds =
    audioClipEditor && audioExcerpt?.mode === 'original'
      ? Math.max(0, audioExcerpt.endSeconds - audioClipEditor.fileStartTime)
      : undefined;

  const handleDurationSecondsCommit = useCallback(
    (seconds: number): string | void => {
      if (!audioClipEditor || !audioExcerpt) return;
      const result = buildValidatedBoundedAudioClipDurationSecondsEdit({
        seconds,
        fileStartTime: audioClipEditor.fileStartTime,
        sourceEndSeconds: audioExcerpt.endSeconds,
        audioDuration: audioClipEditor.audioDuration,
        reverse: audioClipEditor.reverse,
        fadeIn: audioClipEditor.fadeIn,
        fadeOut: audioClipEditor.fadeOut,
      });
      if (result.error) return result.error;
      if (result.edit) {
        onPatch(
          {
            type: 'editAudioClipTiming',
            target,
            edit: result.edit,
          },
          { label: 'Trim Audio Clip' },
        );
      }
    },
    [audioClipEditor, audioExcerpt, onPatch, target],
  );

  return (
    <div className="py-2">
      <FieldRow label="Name:">
        <CommitTextInput
          key={audioClipEditor ? JSON.stringify(target) : undefined}
          value={shared.name}
          onCommit={handleNameCommit}
          settleProjectEdit={Boolean(audioClipEditor)}
        />
      </FieldRow>

      {!target.clips && (
        <FieldRow label="Start Time:">
          <TimeUnitEditor
            settleProjectEdit={Boolean(audioClipEditor)}
            ariaLabel="Start Time"
            valueBeats={shared.startTime.value}
            timeBase={shared.startTime.timeBase}
            timeContext={timeCtx}
            durationMode={false}
            onCommit={handleStartTimeCommit}
          />
        </FieldRow>
      )}

      <FieldRow label="Subjective Duration:">
        <TimeUnitEditor
          settleProjectEdit={Boolean(audioClipEditor)}
          ariaLabel="Duration"
          valueBeats={shared.subjectiveDuration.value}
          timeBase={shared.subjectiveDuration.timeBase}
          timeContext={timeCtx}
          durationMode={true}
          allowedTimeBases={audioAllowedTimeBases}
          localBaseOnly={Boolean(audioExcerpt)}
          referenceStartBeats={audioClipEditor ? shared.startTime.value : undefined}
          exactDurationSeconds={audioExactSeconds}
          onCommitSeconds={
            audioExcerpt?.mode === 'original' ? handleDurationSecondsCommit : undefined
          }
          onCommit={handleDurationCommit}
        />
      </FieldRow>

      <FieldRow label="End Time:">
        <div className={BLUE_INSPECTOR_VALUE_TEXT_CLASS}>
          {formatForBase(
            shared.startTime.value + shared.subjectiveDuration.value,
            shared.startTime.timeBase,
            document.timeContext,
            false,
          )}
        </div>
      </FieldRow>

      <FieldRow label="Color:">
        <ColorSwatch
          color={shared.backgroundColor}
          projectEdit={audioClipEditor !== null}
          onChange={handleColorChange}
        />
      </FieldRow>

      {showSoundObjectFields && (
        <>
          <FieldRow label="Time Behavior:">
            <SelectInput
              value={tb!}
              options={TIME_BEHAVIOR_OPTIONS}
              onChange={handleTimeBehaviorChange}
            />
          </FieldRow>

          {(machineLocalControls ?? target.supportsRepeatPoint) && (
            <>
              <FieldRow label="Use Repeat Point:">
                <input
                  type="checkbox"
                  checked={repeatPointEnabled}
                  disabled={!isRepeat}
                  onChange={(e) => handleUseRepeatPointChange(e.target.checked)}
                  className="accent-blue-accent"
                />
              </FieldRow>

              <FieldRow label="Repeat Point:">
                <TimeUnitEditor
                  settleProjectEdit={Boolean(audioClipEditor)}
                  valueBeats={shared.repeatPoint?.value ?? 0}
                  timeBase={shared.repeatPoint?.timeBase ?? 'beats'}
                  timeContext={timeCtx}
                  durationMode={true}
                  disabled={!repeatPointEnabled}
                  onCommit={handleRepeatPointCommit}
                />
              </FieldRow>
            </>
          )}

          {(machineLocalControls ?? target.supportsNoteProcessorChain) &&
            shared.noteProcessorChain != null && (
              <div className="px-3 py-2 mt-2 border-t border-blue-border">
                <div className="text-role-headline font-bold text-gray-300 mb-1">
                  Note Processors
                </div>
                <NoteProcessorChainEditor
                  key={target.selectionId}
                  chain={shared.noteProcessorChain}
                  namedChainNames={namedChainNames}
                  onImportNamedChain={handleImportNamedChain}
                  onSaveNamedChain={handleSaveNamedChain}
                  onCommit={(updated: NoteProcessorChainSnapshot) => {
                    onPatch({
                      type: 'replaceNoteProcessorChain',
                      target,
                      chain: updated,
                    });
                  }}
                />
              </div>
            )}
        </>
      )}

      {target.displayContext === 'instance' && (
        <div className="px-3 py-2 mt-2 border-t border-blue-border">
          <div className="flex items-center gap-1.5 text-role-body text-blue-accent">
            <span>&#9432;</span>
            <span>Editing library object via Instance</span>
          </div>
        </div>
      )}
    </div>
  );
}
