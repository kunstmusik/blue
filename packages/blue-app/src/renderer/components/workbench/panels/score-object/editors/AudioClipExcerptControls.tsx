import { useEffect, useId, useRef, useState } from 'react';
import type { AudioClipTimingEdit } from '@blue/data';
import { DraftNumberInput } from '../../../../CommitNumberInput';
import { beatsToSeconds } from '../../../../../time/time-unit-logic';
import {
  BLUE_INSPECTOR_FIELD_LABEL_CLASS,
  BLUE_INSPECTOR_INPUT_CLASS as INPUT_CLASS,
} from '../../shared/compactFieldStyles';
import WaveformBody from '../../score/bar-renderers/WaveformBody';
import type { ScoreObjectEditorComponentProps } from '../editor-registry';

export default function AudioClipExcerptControls({
  document,
  onPatch,
}: ScoreObjectEditorComponentProps) {
  const editor = document.editor;
  if (editor.kind !== 'audioClip') return null;
  const id = useId();
  const canonicalStart = editor.fileStartTime;
  const canonicalEnd = editor.excerpt?.endSeconds ?? editor.audioDuration;
  const authoredBpm = editor.excerpt?.sourceBpm;
  const [start, setStart] = useState(String(canonicalStart));
  const [end, setEnd] = useState(String(canonicalEnd));
  const [beats, setBeats] = useState(
    String(
      authoredBpm
        ? Math.round((((canonicalEnd - canonicalStart) * authoredBpm) / 60) * 1e8) / 1e8
        : document.shared.subjectiveDuration.value,
    ),
  );
  const [bpm, setBpm] = useState(authoredBpm === undefined ? '' : String(authoredBpm));
  const [fitUnit, setFitUnit] = useState<'beats' | 'bpm'>('beats');
  const [error, setError] = useState('');
  const [sourceCursor, setSourceCursor] = useState(canonicalStart);
  const [width, setWidth] = useState(0);
  const waveformContainer = useRef<HTMLDivElement>(null);
  const mode = editor.excerpt?.mode ?? 'original';
  const downbeat = Number(start);
  const sourceLength = editor.audioDuration || canonicalEnd;
  const displayEnd = Number(end);
  const calibration =
    fitUnit === 'bpm' ? Number(bpm) : (Number(beats) * 60) / (displayEnd - downbeat);
  const projectStart = document.shared.startTime.value;
  const projectDuration = document.shared.subjectiveDuration.value;

  useEffect(() => {
    const element = waveformContainer.current;
    if (!element) return;
    const Resize = element.ownerDocument.defaultView?.ResizeObserver;
    if (!Resize) return;
    const observer = new Resize(([size]) => setWidth(Math.floor(size.contentRect.width)));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const commit = (edit: AudioClipTimingEdit, label: string) =>
    onPatch({ type: 'editAudioClipTiming', target: document.target, edit }, { label });
  const apply = (action: 'fit' | 'trim', sourceStart = downbeat) => {
    if (
      !(
        start.trim() &&
        end.trim() &&
        sourceStart >= 0 &&
        displayEnd > sourceStart &&
        Number.isFinite(displayEnd) &&
        (sourceLength <= 0 || displayEnd <= sourceLength)
      )
    ) {
      setError('Choose an end after the start and within the recording.');
      return;
    }
    const calibrationValue = Number(fitUnit === 'bpm' ? bpm : beats);
    if (action === 'fit' && !(Number.isFinite(calibrationValue) && calibrationValue > 0)) {
      setError('Enter a positive beat count or source BPM.');
      return;
    }
    const range = { startSeconds: sourceStart, endSeconds: displayEnd };
    const candidateBpm = action === 'fit' ? calibration : mode === 'sync' ? authoredBpm : undefined;
    const seconds =
      candidateBpm === undefined
        ? displayEnd - sourceStart
        : beatsToSeconds(
            projectStart + ((displayEnd - sourceStart) * candidateBpm) / 60,
            document.timeContext,
          ) - beatsToSeconds(projectStart, document.timeContext);
    if (editor.fadeIn + editor.fadeOut > seconds + 1e-9) {
      setError('Shorten the fades to fit the selected passage.');
      return;
    }
    setError('');
    if (action === 'trim') commit({ kind: 'excerpt', ...range }, 'Trim Audio Clip');
    else if (fitUnit === 'bpm')
      commit({ kind: 'fitBpm', bpm: calibrationValue, ...range }, 'Fit Audio Clip to Beats');
    else commit({ kind: 'fitBeats', beats: calibrationValue, ...range }, 'Fit Audio Clip to Beats');
  };
  const clearError = () => setError('');
  const gridStep =
    sourceLength > 0 && calibration > 0 ? ((60 / calibration) * width) / sourceLength : 0;
  const canDraw = width > 0 && sourceLength > 0 && editor.audioFile;
  const left = sourceLength > 0 ? Math.floor((downbeat / sourceLength) * width) : 0;
  const excerptWidth =
    sourceLength > 0 ? Math.floor(((displayEnd - downbeat) / sourceLength) * width) : 0;
  return (
    <form
      className="mx-3 mt-2 rounded border border-blue-border/60 p-2"
      aria-label="AudioClip source timing"
      onSubmit={(event) => {
        event.preventDefault();
        apply('fit');
      }}
      onKeyDown={(event) => {
        if (
          event.key === 'Enter' &&
          !event.nativeEvent.isComposing &&
          (event.target as HTMLElement).matches('input[type="number"]')
        ) {
          event.preventDefault();
          event.currentTarget.requestSubmit();
        }
        if (event.key !== 'Escape') return;
        event.preventDefault();
        setStart(String(canonicalStart));
        setEnd(String(canonicalEnd));
        setFitUnit('beats');
        setBeats(
          String(
            authoredBpm ? ((canonicalEnd - canonicalStart) * authoredBpm) / 60 : projectDuration,
          ),
        );
        setBpm(authoredBpm === undefined ? '' : String(authoredBpm));
        clearError();
      }}
    >
      <div className="mb-2 flex items-center justify-between text-role-subheadline">
        <span>{mode === 'sync' ? 'Synced to project tempo' : 'Original speed'}</span>
        {authoredBpm !== undefined && (
          <button
            type="button"
            className="rounded border border-blue-border px-2 py-1"
            onClick={() =>
              commit(
                { kind: 'mode', mode: mode === 'sync' ? 'original' : 'sync' },
                'Change Audio Clip Speed Mode',
              )
            }
          >
            {mode === 'sync' ? 'Use Original Speed' : 'Use Tempo Sync'}
          </button>
        )}
      </div>
      <div
        ref={waveformContainer}
        role="img"
        aria-label="Recording waveform and source beat grid"
        className="relative h-14 overflow-hidden rounded border border-blue-border/60 bg-app-canvas"
      >
        {canDraw && (
          <WaveformBody
            owner={document.target.ownerKind === 'clips' ? 'clip' : 'score'}
            waveformKey={`aclp:${editor.audioFile}`}
            filePath={editor.audioFile}
            pixelSecond={128}
            pixelsPerBeat={1}
            width={width}
            height={50}
            color="var(--color-app-text)"
            sourceStartSeconds={0}
            sourceSecondsPerPixel={sourceLength / width}
          />
        )}
        {canDraw && excerptWidth > 0 && (
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-y-0 border-x border-app-accent bg-app-accent/15"
            style={{
              left,
              width: excerptWidth,
              backgroundImage:
                gridStep >= 4
                  ? 'linear-gradient(to right, var(--color-app-accent) 1px, transparent 1px)'
                  : undefined,
              backgroundSize: gridStep >= 4 ? `${gridStep}px 100%` : undefined,
            }}
          />
        )}
      </div>
      <div className="flex justify-between text-role-subheadline">
        <span>0 s</span>
        <span>{sourceLength.toFixed(3)} s</span>
      </div>
      {sourceLength > 0 && (
        <div className="mt-1 flex items-center gap-2">
          <input
            aria-label="Source cursor"
            aria-valuetext={`${sourceCursor.toFixed(3)} seconds`}
            className="min-w-0 flex-1"
            type="range"
            min={0}
            max={sourceLength}
            step={0.001}
            value={sourceCursor}
            onChange={(event) => setSourceCursor(event.currentTarget.valueAsNumber)}
          />
          <button
            type="button"
            className="rounded border border-blue-border px-2 py-1"
            onClick={() => apply('trim', sourceCursor)}
          >
            Set Start to Downbeat
          </button>
        </div>
      )}
      <div className="mt-2 grid grid-cols-2 gap-2">
        <label className={BLUE_INSPECTOR_FIELD_LABEL_CLASS} htmlFor={id + '-start'}>
          Start / Downbeat (s)
        </label>
        <label className={BLUE_INSPECTOR_FIELD_LABEL_CLASS} htmlFor={id + '-end'}>
          Source End (s)
        </label>
        <DraftNumberInput
          id={id + '-start'}
          name="sourceStart"
          className={INPUT_CLASS}
          min={0}
          step="any"
          required
          value={start}
          onChange={(value) => {
            setStart(value);
            clearError();
          }}
        />
        <DraftNumberInput
          id={id + '-end'}
          name="sourceEnd"
          className={INPUT_CLASS}
          min={0}
          step="any"
          required
          value={end}
          onChange={(value) => {
            setEnd(value);
            clearError();
          }}
        />
        <label className={BLUE_INSPECTOR_FIELD_LABEL_CLASS} htmlFor={id + '-beats'}>
          Beats
        </label>
        <label className={BLUE_INSPECTOR_FIELD_LABEL_CLASS} htmlFor={id + '-bpm'}>
          Source BPM
        </label>
        <DraftNumberInput
          id={id + '-beats'}
          name="beats"
          className={INPUT_CLASS}
          min={0}
          step="any"
          value={
            fitUnit === 'beats'
              ? beats
              : Number.isFinite(calibration) && displayEnd > downbeat
                ? String(Math.round((((displayEnd - downbeat) * calibration) / 60) * 1e8) / 1e8)
                : ''
          }
          onChange={(value) => {
            setBeats(value);
            setFitUnit('beats');
            clearError();
          }}
        />
        <DraftNumberInput
          id={id + '-bpm'}
          name="sourceBpm"
          className={INPUT_CLASS}
          min={0}
          step="any"
          value={
            fitUnit === 'bpm'
              ? bpm
              : Number.isFinite(calibration) && calibration > 0
                ? String(Math.round(calibration * 1e8) / 1e8)
                : ''
          }
          onChange={(value) => {
            setBpm(value);
            setFitUnit('bpm');
            clearError();
          }}
        />
      </div>
      <div className="mt-2 flex flex-wrap gap-2">
        <button type="submit" className="rounded border border-blue-border px-2 py-1">
          Fit to Beats
        </button>
        <button
          type="button"
          className="rounded border border-blue-border px-2 py-1"
          onClick={() => apply('trim')}
        >
          Set Excerpt
        </button>
      </div>
      {error && (
        <p role="alert" className="mt-1 text-role-subheadline">
          {error}
        </p>
      )}
    </form>
  );
}
