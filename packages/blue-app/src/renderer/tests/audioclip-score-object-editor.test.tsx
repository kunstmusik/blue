// @vitest-environment jsdom

import React, { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { toast } from 'sonner';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import {
  BlueData,
  TrackLayerGroup,
  TrackLayer,
  AudioClip,
  TimeBase,
  TimeContext,
  TimeDuration,
} from '@blue/data';
import {
  applyProjectDocumentPatch,
  createEmptyProjectEditorSnapshot,
  type TimeConversionContext,
  type ScoreObjectEditorDocumentSnapshot,
} from '../../shared/project-editor';
import type { ClipPlaybackStatus, SharedPlaybackStatus } from '../../shared/clip-playback';
import AudioClipScoreObjectEditor from '../components/workbench/panels/score-object/editors/AudioClipScoreObjectEditor';
import ScoreObjectEditorPanel from '../components/workbench/panels/ScoreObjectEditorPanel';
import ScoreObjectPropertiesForm from '../components/workbench/panels/score-object/ScoreObjectPropertiesForm';
import { applyPatchToDocument } from '../components/workbench/panels/score-object/score-object-document-reducer';
import { clearWaveformCache } from '../components/workbench/panels/score/bar-renderers/waveform-cache';
import {
  getProjectHistoryProjection,
  setProjectHistoryProjection,
} from '../hooks/use-project-history';
import { settleHistoryEditors } from '../lib/history-scope-router';
import { usePlaybackStore } from '../stores/playback-store';
import { useProjectStore } from '../stores/project-store';

function setInputValue(input: HTMLInputElement, value: string) {
  const nativeInputValueSetter = Object.getOwnPropertyDescriptor(
    window.HTMLInputElement.prototype,
    'value',
  )?.set;
  if (nativeInputValueSetter) {
    nativeInputValueSetter.call(input, value);
  } else {
    input.value = value;
  }
  input.dispatchEvent(new Event('input', { bubbles: true }));
  input.dispatchEvent(new Event('change', { bubbles: true }));
}

function triggerBlur(input: HTMLInputElement) {
  input.dispatchEvent(new Event('focusout', { bubbles: true }));
  input.dispatchEvent(new Event('blur', { bubbles: false }));
}

describe('AudioClipScoreObjectEditor — Compact UI, TimeUnits, Processing, and Interactions', () => {
  let container: HTMLDivElement | null = null;
  let root: Root | null = null;

  const baseTarget = {
    selectionId: 'sobj-0-0',
    selectedObjectType: 'AudioClip',
    editorObjectType: 'AudioClip',
    ownerKind: 'timeline' as const,
    displayContext: 'timeline' as const,
    location: { rootGroupIndex: 0, containerPath: [], layerIndex: 0, objectIndex: 0 },
    supportsTimeBehavior: false,
    supportsRepeatPoint: false,
    supportsNoteProcessorChain: false,
  };

  type AudioClipEditorOverrides = Partial<
    Extract<ScoreObjectEditorDocumentSnapshot['editor'], { kind: 'audioClip' }>
  > & {
    durationBeats?: number;
  };

  const defaultTimeContext: TimeConversionContext = {
    meterEntries: [{ measure: 1, numBeats: 4, beatLength: 4 }],
    tempoEnabled: false,
    initialTempo: 60,
    sampleRate: 44100,
  };

  const tempo120Context: TimeConversionContext = {
    ...defaultTimeContext,
    tempoEnabled: true,
    initialTempo: 120,
  };

  const createDoc = (
    overrides: AudioClipEditorOverrides = {},
    timeContext: TimeConversionContext = defaultTimeContext,
  ): ScoreObjectEditorDocumentSnapshot => {
    const { durationBeats = 4, ...editorOverrides } = overrides;
    return {
      target: baseTarget,
      shared: {
        target: baseTarget,
        name: 'My Audio Clip',
        startTime: { value: 0, timeBase: 'BEATS', displayText: '0.0000' },
        subjectiveDuration: {
          value: durationBeats,
          timeBase: 'BEATS',
          displayText: `${durationBeats.toFixed(4)}`,
        },
        endTimeDisplay: `${durationBeats.toFixed(4)}`,
        backgroundColor: 0x404040,
      },
      editor: {
        kind: 'audioClip',
        target: baseTarget,
        audioFile: 'samples/kick.wav',
        numChannels: 2,
        audioDuration: 10,
        fileStartTime: 1.5,
        fadeIn: 0.5,
        fadeInType: 'LINEAR',
        fadeOut: 0.75,
        fadeOutType: 'CONSTANT_POWER',
        looping: true,
        gainDb: 0,
        transposeSemitones: 0,
        detuneCents: 0,
        reverse: false,
        invertPolarity: false,
        channelMode: 'stereo',
        ...editorOverrides,
      },
      timeContext,
    };
  };

  beforeEach(() => {
    container = document.createElement('div');
    document.body.appendChild(container);
    root = createRoot(container);
  });

  afterEach(() => {
    if (root && container) {
      act(() => {
        root!.unmount();
      });
    }
    if (container && container.parentNode) {
      container.parentNode.removeChild(container);
    }
    clearWaveformCache();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    useProjectStore.getState().clearProject();
    container = null;
    root = null;
  });

  it.each([
    { Editor: AudioClipScoreObjectEditor, ownerKind: 'timeline', mode: 'original' },
    { Editor: ScoreObjectPropertiesForm, ownerKind: 'clips', mode: 'original' },
    { Editor: AudioClipScoreObjectEditor, ownerKind: 'clips', mode: 'sync' },
    { Editor: ScoreObjectPropertiesForm, ownerKind: 'timeline', mode: 'repitch' },
  ] as const)(
    'edits the audible right edge of a reversed $mode clip in $ownerKind with $Editor.name',
    ({ Editor, ownerKind, mode }) => {
      const original = mode === 'original';
      const doc = createDoc({
        reverse: true,
        fileStartTime: original ? 0.5 : 2,
        audioDuration: 4,
        durationBeats: 3,
        excerpt: { mode, endSeconds: 3.5, ...(original ? {} : { sourceBpm: 120 }) },
        fadeIn: 0.1,
        fadeOut: 0.1,
      });
      doc.target = {
        ...baseTarget,
        ownerKind,
        ...(ownerKind === 'clips'
          ? { clips: { groupId: 'g', trackId: 't', sceneId: 's', clipId: 'c' } }
          : {}),
      };
      const onPatch = vi.fn();
      act(() => root!.render(<Editor document={doc} onPatch={onPatch} />));
      const field = container!.querySelector<HTMLInputElement>('input[aria-label="Duration"]')!;
      act(() => field.focus());
      const commit = (text: string) => {
        act(() => setInputValue(field, text));
        act(() =>
          field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })),
        );
      };

      commit('0');
      expect(onPatch).not.toHaveBeenCalled();
      commit(original ? '3.51' : '7.01');
      expect(container!.querySelector('[role="alert"]')?.textContent).toContain(
        original ? 'remaining recording (3.5 s)' : 'remaining recording (7 beats)',
      );
      expect(onPatch).not.toHaveBeenCalled();

      const value = original ? 1.00012345 : 6;
      commit(String(value));
      expect(onPatch).toHaveBeenCalledExactlyOnceWith(
        {
          type: 'editAudioClipTiming',
          target: doc.target,
          edit: original
            ? { kind: 'excerpt', startSeconds: 3.5 - value, endSeconds: 3.5 }
            : { kind: 'rightEdge', beat: value },
        },
        { label: 'Trim Audio Clip' },
      );
      const changed = applyPatchToDocument(doc, onPatch.mock.calls[0][0]);
      expect(changed.editor).toMatchObject({
        fileStartTime: original ? 3.5 - value : 0.5,
        excerpt: { mode, endSeconds: 3.5 },
      });
      expect(changed.shared.subjectiveDuration.timeBase).toBe(original ? 'SECONDS' : 'BEATS');
      expect(changed.shared.subjectiveDuration.value).toBeCloseTo(value, 12);

      commit(original ? '3.5' : '7');
      const full = applyPatchToDocument(doc, onPatch.mock.calls[1][0]);
      expect(full.editor).toMatchObject({ fileStartTime: 0, excerpt: { endSeconds: 3.5 } });
    },
  );

  it.each(['timeline', 'clips'] as const)(
    'settles only authored drafts in the %s editor before Save',
    async (ownerKind) => {
      const onPatch = vi.fn();
      const initial = createDoc({ fadeIn: 0.123456, fadeOut: 0.234567, fileStartTime: 0.5 });
      initial.target = {
        ...initial.target,
        ownerKind,
        ...(ownerKind === 'clips'
          ? { clips: { groupId: 'g', trackId: 't', sceneId: 's', clipId: 'c' } }
          : {}),
      };
      act(() => root!.render(<AudioClipScoreObjectEditor document={initial} onPatch={onPatch} />));
      const bpm = container!.querySelector<HTMLInputElement>('[aria-label="Source BPM"]')!;
      const beats = container!.querySelector<HTMLInputElement>('[name="beats"]')!;
      const fadeIn = container!.querySelector<HTMLInputElement>('[aria-label="Fade In (s)"]')!;
      const fadeOut = container!.querySelector<HTMLInputElement>('[aria-label="Fade Out (s)"]')!;
      act(() => {
        beats.focus();
        bpm.focus();
        fadeIn.focus();
        fadeOut.focus();
        setInputValue(fadeOut, '0.9');
      });
      act(() =>
        fadeOut.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })),
      );
      act(() => bpm.focus());
      expect(onPatch).not.toHaveBeenCalled();

      act(() => setInputValue(bpm, '129'));
      await act(async () => settleHistoryEditors());
      expect(onPatch).toHaveBeenCalledTimes(1);
      expect(onPatch).toHaveBeenLastCalledWith(
        expect.objectContaining({ edit: expect.objectContaining({ kind: 'fitBpm', bpm: 129 }) }),
        { label: 'Fit Audio Clip to Beats' },
      );
      const gain = container!.querySelector<HTMLInputElement>('[aria-label="Gain (dB)"]')!;
      act(() => gain.focus());
      act(() => setInputValue(gain, '-3.5'));
      await act(async () => settleHistoryEditors());
      act(() => gain.blur());
      expect(onPatch).toHaveBeenCalledTimes(2);
      expect(onPatch).toHaveBeenLastCalledWith(
        expect.objectContaining({ patch: { gainDb: -3.5 } }),
        { label: 'Edit Audio Clip Gain' },
      );
    },
  );

  it.each(['timeline', 'clips'] as const)(
    'settles an AudioClip Name draft once and drops cancelled or superseded edits for %s',
    async (ownerKind) => {
      const doc = createDoc();
      doc.target = {
        ...baseTarget,
        ownerKind,
        ...(ownerKind === 'clips'
          ? { clips: { groupId: 'g', trackId: 't', sceneId: 's', clipId: 'c' } }
          : {}),
      };
      const onPatch = vi.fn();
      const render = (snapshot: ScoreObjectEditorDocumentSnapshot) =>
        act(() =>
          root!.render(<ScoreObjectPropertiesForm document={snapshot} onPatch={onPatch} />),
        );
      render(doc);
      const name = () => container!.querySelector<HTMLInputElement>('input')!;
      const type = (text: string) => {
        act(() => name().focus());
        act(() => setInputValue(name(), text));
      };

      type('Save this clip name');
      await act(async () => settleHistoryEditors());
      expect(onPatch).toHaveBeenCalledExactlyOnceWith(
        {
          type: 'updateSharedProperties',
          target: doc.target,
          patch: { name: 'Save this clip name' },
        },
        { label: 'Rename Audio Clip', phase: 'single' },
      );

      act(() => name().blur());
      expect(onPatch).toHaveBeenCalledTimes(1);

      type('Discard this');
      act(() => {
        name().dispatchEvent(
          new KeyboardEvent('keydown', {
            key: 'Escape',
            bubbles: true,
            cancelable: true,
          }),
        );
        name().blur();
      });
      expect(name().value).toBe('Save this clip name');
      expect(onPatch).toHaveBeenCalledTimes(1);

      type('Discard after target switch');
      const next = {
        ...doc,
        target: {
          ...doc.target,
          selectionId: 'new-clip',
          ...(doc.target.clips ? { clips: { ...doc.target.clips, clipId: 'new-clip' } } : {}),
        },
      };
      render(next);
      expect(name().value).toBe(doc.shared.name);
      await act(async () => settleHistoryEditors());
      expect(onPatch).toHaveBeenCalledTimes(1);

      type('Rename the current clip');
      act(() => name().blur());
      expect(onPatch).toHaveBeenLastCalledWith(
        {
          type: 'updateSharedProperties',
          target: next.target,
          patch: { name: 'Rename the current clip' },
        },
        { label: 'Rename Audio Clip', phase: 'single' },
      );
      expect(onPatch).toHaveBeenCalledTimes(2);
    },
  );

  it.each([AudioClipScoreObjectEditor, ScoreObjectPropertiesForm])(
    'reconciles committed Duration after focused Undo and Redo in $name',
    (Editor) => {
      const onPatch = vi.fn();
      const doc = createDoc({
        durationBeats: 3,
        fileStartTime: 0.5,
        excerpt: { mode: 'original', endSeconds: 3.5 },
      });
      const render = (snapshot: ScoreObjectEditorDocumentSnapshot) =>
        act(() => root!.render(<Editor document={snapshot} onPatch={onPatch} />));
      render(doc);
      const field = container!.querySelector<HTMLInputElement>('input[aria-label="Duration"]')!;
      const format = container!.querySelector<HTMLElement>('[aria-label="Duration format"]')!;
      act(() => field.focus());
      act(() => setInputValue(field, '2oops'));
      act(() => field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })));
      expect(field.getAttribute('aria-invalid')).toBe('true');
      expect(container!.querySelector('[role="alert"]')?.textContent).toContain(
        'valid positive duration',
      );
      expect(onPatch).not.toHaveBeenCalled();
      act(() => setInputValue(field, '1.75'));
      act(() => field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })));
      expect(onPatch).toHaveBeenCalledTimes(1);
      const changed = applyPatchToDocument(doc, onPatch.mock.calls[0][0]);
      render(changed);
      expect(field.value).toBe('1.75');
      expect(format.textContent).toMatch(/Sec/);

      render(doc);
      expect(document.activeElement).toBe(field);
      expect(field.value).toBe('3');
      act(() => field.blur());
      expect(onPatch).toHaveBeenCalledTimes(1);

      act(() => field.focus());
      render(changed);
      expect(field.value).toBe('1.75');
      act(() => setInputValue(field, '1.625'));
      act(() => field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })));
      expect(onPatch).toHaveBeenCalledTimes(2);
      const next = applyPatchToDocument(changed, onPatch.mock.calls[1][0]);
      expect(next.shared.subjectiveDuration).toMatchObject({ value: 1.625, timeBase: 'SECONDS' });
    },
  );

  it.each(['timeline', 'clips'] as const)(
    'rejects overlapping numeric fades and accepts either exact boundary in the %s owner',
    (ownerKind) => {
      const onPatch = vi.fn();
      const doc = createDoc({
        fileStartTime: 0.5,
        excerpt: { mode: 'original', endSeconds: 3.5 },
        fadeIn: 0.123456,
        fadeOut: 0.234567,
      });
      doc.target = { ...doc.target, ownerKind };
      act(() => root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />));
      for (const [side, invalid, exact, key] of [
        ['In', '2.9', '2.765433', 'fadeIn'],
        ['Out', '2.95', '2.876544', 'fadeOut'],
      ] as const) {
        onPatch.mockClear();
        const input = container!.querySelector<HTMLInputElement>(
          `[aria-label="Fade ${side} (s)"]`,
        )!;
        act(() => setInputValue(input, invalid));
        act(() => triggerBlur(input));
        expect(onPatch).not.toHaveBeenCalled();
        expect(container!.querySelector('[role="alert"]')?.textContent).toContain('both fades');

        act(() => setInputValue(input, exact));
        act(() => triggerBlur(input));
        expect(onPatch).toHaveBeenCalledExactlyOnceWith(
          expect.objectContaining({ patch: { [key]: Number(exact) } }),
          { label: 'Edit Audio Clip Fades' },
        );
      }
    },
  );

  it('renders compact header metadata, paired fade controls, and no extraneous Channels row', () => {
    const doc = createDoc();
    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={() => {}} />);
    });

    const audioFileLabel = container!.querySelector('[aria-label="Audio File"]');
    expect(audioFileLabel?.textContent).toBe('kick.wav');
    expect(audioFileLabel?.getAttribute('title')).toBe('samples/kick.wav');

    const textContent = container!.textContent ?? '';
    expect(textContent).toContain('Stereo');
    expect(textContent).toContain('0:00:10.000');
    expect(textContent).not.toContain('Channels');

    const startInput = container!.querySelector<HTMLInputElement>('input[name="sourceStart"]')!;
    expect(startInput.value).toBe('1.5');

    const fadeInInput = container!.querySelector(
      'input[title="Fade in time in seconds"]',
    ) as HTMLInputElement;
    expect(fadeInInput.value).toBe('0:00:00.500');

    const fadeOutInput = container!.querySelector(
      'input[title="Fade out time in seconds"]',
    ) as HTMLInputElement;
    expect(fadeOutInput.value).toBe('0:00:00.750');

    const loopingInput = container!.querySelector('input[type="checkbox"]') as HTMLInputElement;
    expect(loopingInput.checked).toBe(true);

    const selects = container!.querySelectorAll('[role="combobox"]');
    expect(selects.length).toBeGreaterThanOrEqual(5);
  });

  it('rejects overlap and accepts a fade through the exact boundary at the clip placement tempo', () => {
    const onPatch = vi.fn();
    const doc = createDoc(
      { durationBeats: 4, excerpt: { mode: 'sync', sourceBpm: 120, endSeconds: 3.5 } },
      {
        ...tempo120Context,
        initialTempo: 60,
        tempoPoints: [
          { beat: 0, tempo: 60, curveType: 'constant' },
          { beat: 8, tempo: 120, curveType: 'constant' },
        ],
      },
    );
    doc.shared.startTime = { value: 8, timeBase: 'BEATS', displayText: '8.0000' };
    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />);
    });

    const input = container!.querySelector<HTMLInputElement>(
      'input[title="Fade out time in seconds"]',
    )!;
    act(() => setInputValue(input, '2'));
    act(() => input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })));
    expect(onPatch).not.toHaveBeenCalled();
    expect(container!.querySelector('[role="alert"]')?.textContent).toContain('both fades');
    act(() => setInputValue(input, '1.5'));
    act(() => input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })));
    expect(onPatch).toHaveBeenCalledExactlyOnceWith(
      {
        type: 'updateTypeSpecificEditor',
        target: baseTarget,
        patch: { fadeOut: 1.5 },
      },
      { label: 'Edit Audio Clip Fades' },
    );
    expect(input.value).toBe('0:00:01.500');
  });

  it.each([
    {
      offset: 1.5,
      looping: false,
      description:
        'Fade in from 1.500 to 2.000 source seconds. Fade out from 2.750 to 3.500 source seconds.',
    },
    {
      offset: 8.5,
      looping: false,
      description:
        'Fade in from 8.500 to 9.000 source seconds. Fade out from 9.750 to 10.000 source seconds.',
    },
    {
      offset: 8.5,
      looping: true,
      description:
        'Fade in from 8.500 to 9.000 source seconds. Fade out from 9.750 to 10.000 source seconds. Fade out from 0.000 to 0.500 source seconds.',
    },
  ])(
    'shows ordinary Original fades at source offset $offset with looping $looping',
    ({ offset, looping, description }) => {
      const doc = createDoc({ fileStartTime: offset, looping, durationBeats: 2 });
      act(() => {
        root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={() => {}} />);
      });
      const descriptionId = container!
        .querySelector('[role="group"][aria-label="Recording waveform and source beat grid"]')
        ?.getAttribute('aria-describedby');
      expect(document.getElementById(descriptionId!)?.textContent).toBe(description);
    },
  );

  it('locates the output fades at the audible reversed excerpt boundaries', () => {
    const doc = createDoc({
      fileStartTime: 1.5,
      excerpt: { mode: 'original', endSeconds: 3.5 },
      fadeIn: 0.25,
      fadeOut: 0.5,
      reverse: true,
    });
    act(() => root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={() => {}} />));
    const description = container!
      .querySelector('[role="group"][aria-label="Recording waveform and source beat grid"]')!
      .getAttribute('aria-describedby')!;
    expect(document.getElementById(description)?.textContent).toBe(
      'Fade in from 3.250 to 3.500 source seconds. Fade out from 1.500 to 2.000 source seconds.',
    );
  });

  it('draws the selected fade curves, mirrors their phase in reverse, and clips without rescaling', () => {
    const previous = window.ResizeObserver;
    window.ResizeObserver = class {
      constructor(private callback: ResizeObserverCallback) {}
      observe(target: Element) {
        this.callback(
          [{ target, contentRect: { width: 400, height: 160 } } as ResizeObserverEntry],
          this as unknown as ResizeObserver,
        );
      }
      disconnect() {}
    } as typeof ResizeObserver;
    const render = (overrides: AudioClipEditorOverrides) =>
      act(() =>
        root!.render(
          <AudioClipScoreObjectEditor
            document={createDoc({
              fileStartTime: 2,
              excerpt: { mode: 'original', endSeconds: 8 },
              fadeIn: 2,
              fadeOut: 2,
              ...overrides,
            })}
            onPatch={() => {}}
          />,
        ),
      );
    const points = (side: 'in' | 'out', segment = 0) => {
      const polygons = container!.querySelectorAll(`[data-fade="${side}"] polygon`);
      return polygons[segment]!.getAttribute('points')!.split(',').map(Number);
    };
    const yAt = (side: 'in' | 'out', pixel: number, segment?: number) => {
      const coordinates = points(side, segment);
      const index = coordinates.findIndex((value, i) => i % 2 === 0 && value === pixel);
      return index === -1 ? undefined : coordinates[index + 1];
    };
    try {
      render({ fadeInType: 'LINEAR', fadeOutType: 'LINEAR' });
      expect([yAt('in', 80), yAt('in', 120), yAt('in', 160)]).toEqual([16, 8, 0]);
      expect([yAt('out', 240), yAt('out', 280), yAt('out', 320)]).toEqual([0, 8, 16]);

      const nonlinear = { fadeInType: 'SLOW', fadeOutType: 'CONSTANT_POWER' } as const;
      render(nonlinear);
      expect([yAt('in', 120), yAt('out', 280)]).toEqual([14, 4]);
      render({ ...nonlinear, reverse: true });
      expect([yAt('in', 240), yAt('in', 280), yAt('in', 320)]).toEqual([0, 14, 16]);
      expect([yAt('out', 80), yAt('out', 120), yAt('out', 160)]).toEqual([16, 4, 0]);

      const viewport = container!.querySelector(
        '[role="group"][aria-label="Recording waveform and source beat grid"]',
      )!;
      const zoomInAt = (clientX: number) => {
        const event = new WheelEvent('wheel', {
          bubbles: true,
          cancelable: true,
          ctrlKey: true,
          deltaY: -1,
          clientX,
        });
        act(() => viewport.dispatchEvent(event));
        expect(event.defaultPrevented).toBe(true);
      };
      const verticalScroll = new WheelEvent('wheel', {
        bubbles: true,
        cancelable: true,
        deltaY: 40,
      });
      act(() => viewport.dispatchEvent(verticalScroll));
      expect(verticalScroll.defaultPrevented).toBe(false);
      const resetZoom = () =>
        act(() =>
          container!
            .querySelector<HTMLButtonElement>('[aria-label="Reset waveform zoom"]')!
            .click(),
        );
      render(nonlinear);
      zoomInAt(400);
      zoomInAt(400);
      expect(points('in')[0]).toBe(0);
      expect(yAt('in', 0)).toBeLessThan(16);
      expect(yAt('in', 0)).toBeGreaterThan(0);

      render({ fadeInType: 'LINEAR', fadeOutType: 'LINEAR' });
      resetZoom();
      zoomInAt(0);
      zoomInAt(0);
      expect(yAt('out', 400)).toBe(3);

      const legacy: AudioClipEditorOverrides = {
        fileStartTime: 8.5,
        durationBeats: 2,
        excerpt: undefined,
        looping: false,
        fadeIn: 0.5,
        fadeOut: 0.75,
        fadeOutType: 'LINEAR',
      };
      resetZoom();
      render(legacy);
      expect(yAt('out', 400)).toBe(5);
      zoomInAt(400);
      expect(yAt('out', 400)).toBe(5);
      resetZoom();
      render({ ...legacy, reverse: true });
      expect(yAt('out', 0)).toBe(5);
      zoomInAt(0);
      expect(yAt('out', 0)).toBe(5);

      resetZoom();
      render({ ...legacy, looping: true });
      expect(yAt('out', 400)).toBe(5);
      expect(yAt('out', 0, 1)).toBe(5);
      expect(yAt('out', 20, 1)).toBe(16);
    } finally {
      window.ResizeObserver = previous;
    }
  });

  it('checks prospective Fit from Original with the effective playback tempo and commits immediately', () => {
    const onPatch = vi.fn();
    const doc = createDoc({
      durationBeats: 2,
      playbackTempoPoints: [{ beat: 0, tempo: 120, curveType: 'constant' }],
    });
    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />);
    });

    const syncButton = Array.from(container!.querySelectorAll('button')).find(
      (btn) => btn.textContent === 'Sync',
    )!;
    act(() => syncButton.click());
    expect(onPatch).not.toHaveBeenCalled();
    expect(container!.textContent).toContain('Shorten the fades to fit the selected passage.');

    const beats = container!.querySelector<HTMLInputElement>('input[name="beats"]')!;
    act(() => setInputValue(beats, '3'));
    act(() => beats.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })));
    expect(onPatch).toHaveBeenCalledWith(
      {
        type: 'editAudioClipTiming',
        target: baseTarget,
        edit: { kind: 'fitBeats', beats: 3, startSeconds: 1.5, endSeconds: 10, mode: 'sync' },
      },
      { label: 'Fit Audio Clip to Beats' },
    );
  });

  it('shows only the audible part of the legacy Score envelope under Global Score tempo', () => {
    const doc = createDoc({
      durationBeats: 2,
      fileStartTime: 1.5,
      fadeIn: 0.25,
      fadeOut: 0.5,
      playbackTempoPoints: [{ beat: 0, tempo: 90, curveType: 'constant' }],
    });
    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={() => {}} />);
    });
    const descriptionId = container!
      .querySelector('[role="group"][aria-label="Recording waveform and source beat grid"]')
      ?.getAttribute('aria-describedby');
    expect(document.getElementById(descriptionId!)?.textContent).toBe(
      'Fade in from 1.500 to 1.750 source seconds.',
    );
    expect(container!.querySelector('[data-fade="out"]')).toBeNull();
  });

  it('handles Fade In text commit, parsing timecode and rejecting overlap with Fade Out', () => {
    const onPatch = vi.fn();
    const doc = createDoc({ durationBeats: 4, fadeOut: 1.0 });

    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />);
    });

    const fadeInInput = container!.querySelector(
      'input[title="Fade in time in seconds"]',
    ) as HTMLInputElement;

    act(() => {
      setInputValue(fadeInInput, '2.25');
    });
    act(() => {
      fadeInInput.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    });

    expect(onPatch).toHaveBeenCalledWith(
      {
        type: 'updateTypeSpecificEditor',
        target: baseTarget,
        patch: { fadeIn: 2.25 },
      },
      { label: 'Edit Audio Clip Fades' },
    );
    expect(fadeInInput.value).toBe('0:00:02.250');

    onPatch.mockClear();

    act(() => {
      setInputValue(fadeInInput, '5.0');
    });
    act(() => {
      triggerBlur(fadeInInput);
    });

    expect(onPatch).not.toHaveBeenCalled();
    expect(container!.querySelector('[role="alert"]')?.textContent).toContain('both fades');
    expect(fadeInInput.value).toBe('0:00:00.500');
  });

  it('handles Fade Out text commit, parsing timecode and rejecting overlap with Fade In', () => {
    const onPatch = vi.fn();
    const doc = createDoc({ durationBeats: 5, fadeIn: 1.5 });

    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />);
    });

    const fadeOutInput = container!.querySelector(
      'input[title="Fade out time in seconds"]',
    ) as HTMLInputElement;

    act(() => {
      setInputValue(fadeOutInput, '0:00:02.000');
    });
    act(() => {
      fadeOutInput.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    });

    expect(onPatch).toHaveBeenCalledWith(
      {
        type: 'updateTypeSpecificEditor',
        target: baseTarget,
        patch: { fadeOut: 2.0 },
      },
      { label: 'Edit Audio Clip Fades' },
    );
    expect(fadeOutInput.value).toBe('0:00:02.000');

    onPatch.mockClear();

    act(() => {
      setInputValue(fadeOutInput, '10.0');
    });
    act(() => {
      triggerBlur(fadeOutInput);
    });

    expect(onPatch).not.toHaveBeenCalled();
    expect(container!.querySelector('[role="alert"]')?.textContent).toContain('both fades');
    expect(fadeOutInput.value).toBe('0:00:00.750');
  });

  it('rejects seconds-based fades exceeding the beat duration at the active tempo', () => {
    const onPatch = vi.fn();
    const doc = createDoc({ durationBeats: 20, fadeOut: 0 }, tempo120Context);

    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />);
    });

    const fadeInInput = container!.querySelector(
      'input[title="Fade in time in seconds"]',
    ) as HTMLInputElement;
    act(() => {
      setInputValue(fadeInInput, '15');
      fadeInInput.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    });

    expect(onPatch).not.toHaveBeenCalled();
    expect(container!.querySelector('[role="alert"]')?.textContent).toContain('both fades');
    expect(fadeInInput.value).toBe('0:00:00.500');
  });

  it('clamps the duration editor in canonical beats at the active tempo', () => {
    const onPatch = vi.fn();
    const doc = createDoc(
      {
        durationBeats: 30,
        audioDuration: 10,
        fileStartTime: 0,
        looping: false,
      },
      tempo120Context,
    );

    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />);
    });

    const durationInput = container!.querySelector<HTMLInputElement>(
      'input[aria-label="Duration"]',
    )!;
    act(() => {
      setInputValue(durationInput, '40');
      durationInput.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    });

    expect(onPatch).toHaveBeenCalledWith(
      {
        type: 'updateSharedProperties',
        target: baseTarget,
        patch: { subjectiveDuration: { value: 20, timeBase: 'BEATS' } },
      },
      { label: 'Edit Audio Clip Duration' },
    );
  });

  it('optimistically clamps duration in beats when tempo is enabled', () => {
    const doc = createDoc(
      {
        durationBeats: 30,
        audioDuration: 10,
        fileStartTime: 0,
      },
      tempo120Context,
    );

    const next = applyPatchToDocument(doc, {
      type: 'updateTypeSpecificEditor',
      target: baseTarget,
      patch: { looping: false },
    });

    expect(next.shared.subjectiveDuration.value).toBe(20);
  });

  it('rejects malformed time text instead of committing a partial number', () => {
    const onPatch = vi.fn();
    const doc = createDoc({ fadeIn: 0.5 });

    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />);
    });

    const fadeInInput = container!.querySelector(
      'input[title="Fade in time in seconds"]',
    ) as HTMLInputElement;
    act(() => {
      setInputValue(fadeInInput, '1.5s');
      triggerBlur(fadeInInput);
    });

    expect(onPatch).not.toHaveBeenCalled();
    expect(fadeInInput.value).toBe('0:00:00.500');

    act(() => {
      setInputValue(fadeInInput, '0:00:02oops');
      triggerBlur(fadeInInput);
    });

    expect(onPatch).not.toHaveBeenCalled();
    expect(fadeInInput.value).toBe('0:00:00.500');
  });

  it('reverts Fade In and Fade Out drafts on Escape key without patching', () => {
    const onPatch = vi.fn();
    const doc = createDoc({ fadeIn: 0.5, fadeOut: 0.75 });

    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />);
    });

    const fadeInInput = container!.querySelector(
      'input[title="Fade in time in seconds"]',
    ) as HTMLInputElement;
    const fadeOutInput = container!.querySelector(
      'input[title="Fade out time in seconds"]',
    ) as HTMLInputElement;

    act(() => {
      setInputValue(fadeInInput, '99.9');
      fadeInInput.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    });
    expect(fadeInInput.value).toBe('0:00:00.500');
    expect(onPatch).not.toHaveBeenCalled();

    act(() => {
      setInputValue(fadeOutInput, 'invalid');
      fadeOutInput.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    });
    expect(fadeOutInput.value).toBe('0:00:00.750');
    expect(onPatch).not.toHaveBeenCalled();
  });

  it('edits fitted duration through the same absolute right edge as a pointer trim', () => {
    const onPatch = vi.fn();
    const doc = createDoc(
      {
        excerpt: { mode: 'sync', sourceBpm: 120, endSeconds: 8 },
        fileStartTime: 6,
        audioDuration: 10,
        fadeIn: 0,
        fadeOut: 0,
      },
      tempo120Context,
    );
    doc.shared.startTime.value = 6;
    act(() => root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />));
    const input = container!.querySelector<HTMLInputElement>('input[aria-label="Duration"]')!;
    act(() => {
      setInputValue(input, '2');
      input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    });
    expect(onPatch).toHaveBeenCalledExactlyOnceWith(
      { type: 'editAudioClipTiming', target: baseTarget, edit: { kind: 'rightEdge', beat: 8 } },
      { label: 'Trim Audio Clip' },
    );
  });

  it('fits a timeline selection through immediate-commit numeric inputs and ÷2 / ×2 buttons', () => {
    const onPatch = vi.fn();
    act(() =>
      root!.render(
        <AudioClipScoreObjectEditor
          document={createDoc({ fileStartTime: 6, audioDuration: 8, fadeIn: 0, fadeOut: 0 })}
          onPatch={onPatch}
        />,
      ),
    );
    const beats = container!.querySelector<HTMLInputElement>('input[name="beats"]')!;
    expect(beats.labels?.[0]?.textContent).toBe('Beats');
    act(() => setInputValue(beats, '6'));
    expect(container!.querySelector<HTMLInputElement>('input[name="sourceBpm"]')?.value).toBe(
      '180',
    );
    act(() => beats.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })));
    expect(beats.value).toBe('4');
    expect(onPatch).not.toHaveBeenCalled();

    act(() => setInputValue(beats, '4'));
    act(() => beats.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })));
    expect(onPatch).toHaveBeenCalledExactlyOnceWith(
      {
        target: baseTarget,
        type: 'editAudioClipTiming',
        edit: { kind: 'fitBeats', beats: 4, startSeconds: 6, endSeconds: 8, mode: 'sync' },
      },
      { label: 'Fit Audio Clip to Beats' },
    );

    onPatch.mockClear();
    const doubleBtn = container!.querySelector<HTMLButtonElement>(
      'button[aria-label="Double beats"]',
    )!;
    act(() => doubleBtn.click());
    expect(onPatch).toHaveBeenCalledExactlyOnceWith(
      {
        target: baseTarget,
        type: 'editAudioClipTiming',
        edit: { kind: 'fitBeats', beats: 8, startSeconds: 6, endSeconds: 8, mode: 'sync' },
      },
      { label: 'Fit Audio Clip to Beats' },
    );
  });

  it('preserves a nonzero source start when a blank draft is followed by an end edit', () => {
    const onPatch = vi.fn();
    const doc = createDoc({
      audioDuration: 10,
      fileStartTime: 1.5,
      excerpt: { mode: 'original', endSeconds: 3.5 },
      fadeIn: 0,
      fadeOut: 0,
    });
    act(() => root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />));
    const start = container!.querySelector<HTMLInputElement>('input[name="sourceStart"]')!;
    const end = container!.querySelector<HTMLInputElement>('input[name="sourceEnd"]')!;
    act(() => setInputValue(start, ''));
    act(() => start.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })));
    expect(onPatch).not.toHaveBeenCalled();
    act(() => setInputValue(end, '4'));
    act(() => end.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })));
    expect(onPatch).toHaveBeenCalledExactlyOnceWith(
      {
        type: 'editAudioClipTiming',
        target: baseTarget,
        edit: { kind: 'excerpt', startSeconds: 1.5, endSeconds: 4 },
      },
      { label: 'Trim Audio Clip' },
    );
  });

  it('rejects trim to EOF and retains the native-speed remainder for a new non-looping clip', () => {
    const onPatch = vi.fn();
    const doc = createDoc({
      audioDuration: 4,
      fileStartTime: 0,
      durationBeats: 4,
      looping: false,
      fadeIn: 0,
      fadeOut: 0,
    });
    act(() => root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />));
    const input = container!.querySelector<HTMLInputElement>('input[name="sourceStart"]')!;
    act(() => setInputValue(input, '4'));
    act(() => input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })));
    expect(onPatch).not.toHaveBeenCalled();
    expect(container!.querySelector('[role="alert"]')?.textContent).toContain(
      'within the recording',
    );

    act(() => setInputValue(input, '1'));
    act(() => input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })));
    expect(onPatch).toHaveBeenCalledExactlyOnceWith(
      {
        type: 'editAudioClipTiming',
        target: baseTarget,
        edit: { kind: 'excerpt', startSeconds: 1, endSeconds: 4 },
      },
      { label: 'Trim Audio Clip' },
    );
    const trimmed = applyPatchToDocument(doc, onPatch.mock.calls[0][0]);
    expect(trimmed.shared.subjectiveDuration).toMatchObject({ value: 3, timeBase: 'SECONDS' });
  });

  it('enforces appropriate TimeUnits for bounded Original vs Sync clips in both editors', () => {
    const originalDoc = createDoc(
      {
        fileStartTime: 1,
        audioDuration: 10,
        excerpt: { mode: 'original', endSeconds: 3 },
        durationBeats: 6,
      },
      tempo120Context,
    );
    originalDoc.shared.subjectiveDuration = {
      value: 4,
      timeBase: 'SECONDS',
      displayText: '2.0000',
    };
    const onPatch = vi.fn();

    act(() => {
      root!.render(
        <div>
          <AudioClipScoreObjectEditor document={originalDoc} onPatch={onPatch} />
          <ScoreObjectPropertiesForm document={originalDoc} onPatch={onPatch} />
        </div>,
      );
    });

    // Bounded Original duration input displays exact 2s (not tempo-warped) and accepts wall-clock seconds.
    const editorDuration = container!.querySelector<HTMLInputElement>(
      'input[aria-label="Duration"]',
    )!;
    expect(editorDuration.value).toBe('2');
    act(() => {
      setInputValue(editorDuration, '3.5');
      editorDuration.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    });
    expect(onPatch).toHaveBeenCalledWith(
      {
        type: 'editAudioClipTiming',
        target: baseTarget,
        edit: { kind: 'excerpt', startSeconds: 1, endSeconds: 4.5 },
      },
      { label: 'Trim Audio Clip' },
    );
  });

  it('edits gain, normalize, polarity, reverse, pitch, channel mode, repitch, relink, and Clips mode', async () => {
    const onPatch = vi.fn();
    const editAudioClipMedia = vi.fn().mockResolvedValue({ status: 'cancelled' });
    const prevBlueApi = window.blueAPI;
    const commitProjectHistory = vi.fn().mockResolvedValue({ status: 'committed', revision: 1 });
    window.blueAPI = { ...prevBlueApi, editAudioClipMedia, commitProjectHistory };
    const previousDocumentId = useProjectStore.getState().documentId;
    useProjectStore.setState({ documentId: 'media-editor-test' });

    try {
      const clipsTarget = {
        ...baseTarget,
        selectionId: 'clip-1',
        ownerKind: 'clips' as const,
        displayContext: 'clips' as const,
        location: undefined,
        clips: { sceneId: 'scene-1', groupId: 'g-1', trackId: 't-1', clipId: 'clip-1' },
      };
      const doc = createDoc({
        target: clipsTarget,
        excerpt: { mode: 'repitch', sourceBpm: 120, endSeconds: 5 },
        clipMode: 'oneShot',
      });
      doc.target = clipsTarget;

      act(() => {
        root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />);
      });

      // Pitch & Detune are disabled in Re-Pitch mode
      const pitchInput = container!.querySelector<HTMLInputElement>(
        'input[aria-label="Pitch (semitones)"]',
      )!;
      const detuneInput = container!.querySelector<HTMLInputElement>(
        'input[aria-label="Detune (cents)"]',
      )!;
      expect(pitchInput.disabled).toBe(true);
      expect(detuneInput.disabled).toBe(true);

      const normBtn = container!.querySelector<HTMLButtonElement>(
        'button[aria-label="Normalize Gain"]',
      )!;
      await act(async () => normBtn.click());
      expect(editAudioClipMedia).toHaveBeenCalledWith(
        expect.objectContaining({
          kind: 'normalize',
          documentId: 'media-editor-test',
          selectionId: clipsTarget.selectionId,
          clips: clipsTarget.clips,
        }),
      );

      // Polarity & Reverse
      onPatch.mockClear();
      act(() =>
        container!
          .querySelector<HTMLButtonElement>('button[aria-label="Invert Polarity"]')!
          .click(),
      );
      expect(onPatch).toHaveBeenCalledWith(
        {
          type: 'updateTypeSpecificEditor',
          target: clipsTarget,
          patch: { invertPolarity: true },
        },
        { label: 'Toggle Audio Clip Polarity' },
      );

      onPatch.mockClear();
      act(() =>
        container!.querySelector<HTMLButtonElement>('button[aria-label="Reverse"]')!.click(),
      );
      expect(onPatch).toHaveBeenCalledWith(
        {
          type: 'updateTypeSpecificEditor',
          target: clipsTarget,
          patch: { reverse: true },
        },
        { label: 'Toggle Audio Clip Reverse' },
      );

      onPatch.mockClear();
      await act(async () => {
        container!
          .querySelector<HTMLButtonElement>('button[aria-label="Replace Audio File"]')!
          .click();
      });
      expect(editAudioClipMedia).toHaveBeenCalledWith(
        expect.objectContaining({
          kind: 'relink',
          documentId: 'media-editor-test',
          selectionId: clipsTarget.selectionId,
          clips: clipsTarget.clips,
        }),
      );
      expect(onPatch).not.toHaveBeenCalled();

      // Clips bin Loop toggle dispatches clips patch
      const loopBtn = Array.from(container!.querySelectorAll('button')).find(
        (btn) => btn.textContent === 'Loop',
      )!;
      await act(async () => loopBtn.click());
      expect(commitProjectHistory).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          documentId: 'media-editor-test',
          patches: [
            {
              clips: {
                type: 'updateClip',
                sceneId: 'scene-1',
                track: {
                  rootGroupId: 'g-1',
                  trackId: 't-1',
                  projectSessionId: expect.any(Number),
                  projectRevision: expect.any(Number),
                },
                clipId: 'clip-1',
                mode: 'loop',
              },
            },
          ],
          label: 'Change Clip Playback Mode',
        }),
      );
    } finally {
      useProjectStore.setState({ documentId: previousDocumentId });
      window.blueAPI = prevBlueApi;
    }
  });

  it('keeps fractional detune input valid and commits the supplied cents', () => {
    const onPatch = vi.fn();
    act(() =>
      root!.render(<AudioClipScoreObjectEditor document={createDoc()} onPatch={onPatch} />),
    );
    const input = container!.querySelector<HTMLInputElement>('input[aria-label="Detune (cents)"]')!;
    act(() => {
      input.focus();
      setInputValue(input, '-25.5');
    });
    expect(input.validity.valid).toBe(true);
    act(() => triggerBlur(input));
    expect(onPatch).toHaveBeenCalledWith(
      expect.objectContaining({ patch: { detuneCents: -25.5 } }),
      { label: 'Edit Audio Clip Pitch' },
    );
  });

  it('drops an old mode change error after the Audio Clip editor switches bins', async () => {
    const previousApi = window.blueAPI;
    const previousDocumentId = useProjectStore.getState().documentId;
    const commit = Promise.withResolvers<{ status: 'failed'; error: string }>();
    const commitProjectHistory = vi.fn().mockReturnValue(commit.promise);
    window.blueAPI = { ...previousApi, commitProjectHistory };
    useProjectStore.setState({ documentId: 'clip-mode-test' });
    const renderClip = (clipId: string) => {
      const doc = createDoc({ clipMode: 'oneShot' });
      doc.target = {
        ...baseTarget,
        selectionId: clipId,
        ownerKind: 'clips',
        displayContext: 'clips',
        location: undefined,
        clips: { sceneId: 'scene', groupId: 'group', trackId: 'track', clipId },
      };
      act(() => root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={vi.fn()} />));
    };
    try {
      renderClip('first');
      const loop = Array.from(container!.querySelectorAll('button')).find(
        (button) => button.textContent === 'Loop',
      )!;
      await act(async () => loop.click());
      expect(commitProjectHistory).toHaveBeenCalledTimes(1);

      renderClip('second');
      await act(async () => commit.resolve({ status: 'failed', error: 'Previous clip changed.' }));
      expect(container!.textContent).not.toContain('Previous clip changed.');
    } finally {
      useProjectStore.setState({ documentId: previousDocumentId });
      window.blueAPI = previousApi;
    }
  });

  it('triggers timeline audition on Preview click', () => {
    const auditionSpy = vi
      .spyOn(usePlaybackStore.getState(), 'auditionScoreObjects')
      .mockResolvedValue();
    const doc = createDoc();
    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={() => {}} />);
    });
    act(() =>
      container!
        .querySelector<HTMLButtonElement>('button[aria-label="Preview Audio Clip"]')!
        .click(),
    );
    expect(auditionSpy).toHaveBeenCalledWith([baseTarget.selectionId]);
    auditionSpy.mockRestore();
  });

  it('updates cross-panel AudioClip document optimistically for editAudioClipTiming', () => {
    const doc = createDoc({ fileStartTime: 2, audioDuration: 10, durationBeats: 4 });
    const next = applyPatchToDocument(doc, {
      type: 'editAudioClipTiming',
      target: baseTarget,
      edit: { kind: 'fitBpm', bpm: 120, startSeconds: 2, endSeconds: 4, mode: 'repitch' },
    });
    expect(next.editor.kind === 'audioClip' && next.editor.excerpt).toEqual({
      mode: 'repitch',
      endSeconds: 4,
      sourceBpm: 120,
    });
    expect(next.shared.subjectiveDuration.value).toBe(4);
    expect(next.shared.subjectiveDuration.timeBase).toBe('BEATS');
  });

  it('supports waveform pointer drags, Escape/pointercancel cancellation, Alt-slip, and D downbeat shortcut', () => {
    const prevResizeObserver = window.ResizeObserver;
    const prevGetBCR = HTMLElement.prototype.getBoundingClientRect;
    const onPatch = vi.fn();
    const PointerCtor = window.PointerEvent ?? window.MouseEvent;

    class MockResizeObserver {
      private cb: ResizeObserverCallback;
      constructor(cb: ResizeObserverCallback) {
        this.cb = cb;
      }
      observe(target: Element) {
        this.cb(
          [
            {
              target,
              contentRect: { width: 400, height: 160 } as DOMRectReadOnly,
            } as ResizeObserverEntry,
          ],
          this as unknown as ResizeObserver,
        );
      }
      unobserve() {}
      disconnect() {}
    }
    window.ResizeObserver = MockResizeObserver as unknown as typeof ResizeObserver;
    HTMLElement.prototype.getBoundingClientRect = function () {
      return {
        x: 0,
        y: 0,
        left: 0,
        top: 0,
        right: 400,
        bottom: 160,
        width: 400,
        height: 160,
        toJSON: () => ({}),
      } as DOMRect;
    };

    try {
      const doc = createDoc({
        audioDuration: 10,
        fileStartTime: 1,
        fadeIn: 0.25,
        fadeOut: 0.25,
        excerpt: { mode: 'original', endSeconds: 6 },
      });

      act(() => {
        root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />);
      });

      const startHandle = container!.querySelector<HTMLElement>('[data-handle="excerpt-start"]')!;
      expect(startHandle).toBeTruthy();

      // 1. Pointer drag on excerpt-start (+40px out of 400px over 10s = +1.0s => 2.0s)
      act(() => {
        startHandle.dispatchEvent(
          new PointerCtor('pointerdown', {
            bubbles: true,
            cancelable: true,
            button: 0,
            clientX: 40,
          }),
        );
      });
      act(() => {
        document.dispatchEvent(new PointerCtor('pointermove', { bubbles: true, clientX: 80 }));
        document.dispatchEvent(new PointerCtor('pointerup', { bubbles: true, clientX: 80 }));
      });
      expect(onPatch).toHaveBeenCalledWith(
        {
          type: 'editAudioClipTiming',
          target: baseTarget,
          edit: { kind: 'excerpt', startSeconds: 2, endSeconds: 6 },
        },
        { label: 'Trim Audio Clip' },
      );

      // 2. Escape cancels drag without committing
      onPatch.mockClear();
      act(() => {
        startHandle.dispatchEvent(
          new PointerCtor('pointerdown', {
            bubbles: true,
            cancelable: true,
            button: 0,
            clientX: 40,
          }),
        );
      });
      act(() => {
        document.dispatchEvent(new PointerCtor('pointermove', { bubbles: true, clientX: 80 }));
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        document.dispatchEvent(new PointerCtor('pointerup', { bubbles: true, clientX: 80 }));
      });
      expect(onPatch).not.toHaveBeenCalled();

      // 3. pointercancel cancels drag without committing
      act(() => {
        startHandle.dispatchEvent(
          new PointerCtor('pointerdown', {
            bubbles: true,
            cancelable: true,
            button: 0,
            clientX: 40,
          }),
        );
      });
      act(() => {
        document.dispatchEvent(new PointerCtor('pointermove', { bubbles: true, clientX: 80 }));
        document.dispatchEvent(new PointerCtor('pointercancel', { bubbles: true }));
      });
      expect(onPatch).not.toHaveBeenCalled();

      // A canonical revision supersedes a pending pointer edit before pointerup.
      const oldProjection = getProjectHistoryProjection();
      try {
        const end = container!.querySelector<HTMLElement>('[data-handle="excerpt-end"]')!;
        act(() => {
          end.dispatchEvent(
            new PointerCtor('pointerdown', {
              bubbles: true,
              button: 0,
              clientX: 240,
              pointerId: 1,
            }),
          );
          document.dispatchEvent(new PointerCtor('pointermove', { clientX: 225, pointerId: 1 }));
        });
        expect(end.getAttribute('aria-valuenow')).not.toBe('6');
        act(() =>
          setProjectHistoryProjection({
            ...oldProjection,
            revision: (oldProjection?.revision ?? 0) + 1,
          } as NonNullable<typeof oldProjection>),
        );
        expect(end.getAttribute('aria-valuenow')).toBe('6');
        act(() =>
          document.dispatchEvent(new PointerCtor('pointerup', { clientX: 225, pointerId: 1 })),
        );
        expect(onPatch).not.toHaveBeenCalled();
      } finally {
        act(() => setProjectHistoryProjection(oldProjection));
      }

      // Holding an arrow keeps one edit per deliberate key press.
      const fadeInHandle = container!.querySelector<HTMLElement>('[data-handle="fade-in"]')!;
      act(() => {
        for (const repeat of [false, true, true]) {
          fadeInHandle.dispatchEvent(
            new KeyboardEvent('keydown', {
              key: 'ArrowRight',
              bubbles: true,
              cancelable: true,
              repeat,
            }),
          );
        }
      });
      expect(onPatch).toHaveBeenCalledExactlyOnceWith(
        {
          type: 'updateTypeSpecificEditor',
          target: baseTarget,
          patch: { fadeIn: 0.26 },
        },
        { label: 'Edit Audio Clip Fades' },
      );
      onPatch.mockClear();

      // 4. Dragging fade-in handle (+20px out of 400px over 10s = +0.5s => 0.75s)
      act(() => {
        fadeInHandle.dispatchEvent(
          new PointerCtor('pointerdown', {
            bubbles: true,
            cancelable: true,
            button: 0,
            clientX: 50,
          }),
        );
      });
      act(() => {
        document.dispatchEvent(new PointerCtor('pointermove', { bubbles: true, clientX: 70 }));
        document.dispatchEvent(new PointerCtor('pointerup', { bubbles: true, clientX: 70 }));
      });
      expect(onPatch).toHaveBeenCalledWith(
        {
          type: 'updateTypeSpecificEditor',
          target: baseTarget,
          patch: { fadeIn: 0.75 },
        },
        { label: 'Edit Audio Clip Fades' },
      );

      // 5. Alt+drag on waveform body inside active excerpt performs slip edit
      onPatch.mockClear();
      const viewport = container!.querySelector<HTMLElement>(
        '[role="group"][aria-label="Recording waveform and source beat grid"]',
      )!;
      act(() => {
        viewport.dispatchEvent(
          new PointerCtor('pointerdown', {
            bubbles: true,
            cancelable: true,
            button: 0,
            altKey: true,
            clientX: 120,
          }),
        );
      });
      act(() => {
        document.dispatchEvent(new PointerCtor('pointermove', { bubbles: true, clientX: 160 }));
        document.dispatchEvent(new PointerCtor('pointerup', { bubbles: true, clientX: 160 }));
      });
      expect(onPatch).toHaveBeenCalledWith(
        {
          type: 'editAudioClipTiming',
          target: baseTarget,
          edit: { kind: 'slip', startSeconds: 2 },
        },
        { label: 'Slip Audio Clip' },
      );

      // 6. Click sets cursor then pressing D commits downbeat at cursor
      onPatch.mockClear();
      act(() => {
        viewport.dispatchEvent(
          new PointerCtor('pointerdown', {
            bubbles: true,
            cancelable: true,
            button: 0,
            clientX: 100, // 100/400 * 10s = 2.5s
          }),
        );
      });
      act(() => {
        viewport.dispatchEvent(new KeyboardEvent('keydown', { key: 'd', bubbles: true }));
      });
      expect(onPatch).toHaveBeenCalledWith(
        {
          type: 'editAudioClipTiming',
          target: baseTarget,
          edit: { kind: 'excerpt', startSeconds: 2.5, endSeconds: 6 },
        },
        { label: 'Trim Audio Clip' },
      );
      // A native non-looping import uses the same excerpt edit for keyboard and pointer.
      onPatch.mockClear();
      const native = createDoc({
        fileStartTime: 0,
        audioDuration: 4,
        durationBeats: 4,
        looping: false,
        fadeIn: 0,
        fadeOut: 0,
      });
      act(() => root!.render(<AudioClipScoreObjectEditor document={native} onPatch={onPatch} />));
      const nativeStart = container!.querySelector<HTMLElement>('[data-handle="excerpt-start"]')!;
      act(() => {
        for (const repeat of [false, true, true]) {
          nativeStart.dispatchEvent(
            new KeyboardEvent('keydown', {
              key: 'ArrowRight',
              bubbles: true,
              cancelable: true,
              repeat,
            }),
          );
        }
      });
      expect(onPatch).toHaveBeenCalledExactlyOnceWith(
        {
          type: 'editAudioClipTiming',
          target: baseTarget,
          edit: { kind: 'excerpt', startSeconds: 0.01, endSeconds: 4 },
        },
        { label: 'Trim Audio Clip' },
      );
      act(() => {
        nativeStart.dispatchEvent(
          new PointerCtor('pointerdown', {
            bubbles: true,
            button: 0,
            clientX: 0,
            pointerId: 2,
          }),
        );
        document.dispatchEvent(new PointerCtor('pointermove', { clientX: 100, pointerId: 2 }));
        document.dispatchEvent(new PointerCtor('pointerup', { clientX: 100, pointerId: 2 }));
      });
      expect(onPatch).toHaveBeenLastCalledWith(
        {
          type: 'editAudioClipTiming',
          target: baseTarget,
          edit: { kind: 'excerpt', startSeconds: 1, endSeconds: 4 },
        },
        { label: 'Trim Audio Clip' },
      );
    } finally {
      window.ResizeObserver = prevResizeObserver;
      HTMLElement.prototype.getBoundingClientRect = prevGetBCR;
    }
  });

  it('bounds the beat ruler to visible beats and pixel spacing at full view and deep zoom', () => {
    const previous = window.ResizeObserver;
    window.ResizeObserver = class {
      constructor(private callback: ResizeObserverCallback) {}
      observe(target: Element) {
        this.callback(
          [{ target, contentRect: { width: 863, height: 160 } } as ResizeObserverEntry],
          this as unknown as ResizeObserver,
        );
      }
      disconnect() {}
    } as typeof ResizeObserver;

    try {
      const doc = createDoc({
        audioDuration: 4,
        fileStartTime: 0,
        durationBeats: 32768,
        excerpt: { mode: 'sync', sourceBpm: 491520, endSeconds: 4 },
      });
      act(() => root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={() => {}} />));
      const ruler = container!.querySelector<HTMLElement>('[data-source-ruler]')!;
      const read = () =>
        Array.from(ruler.children).map((tick) => ({
          beat: Number(tick.textContent) - 1,
          px: parseFloat((tick as HTMLElement).style.left),
        }));
      const full = read();
      expect(full.length).toBeLessThanOrEqual(19);
      expect(full[0]).toEqual({ beat: 0, px: 0 });
      expect(full[1]?.px).toBeCloseTo((full[1]!.beat / 32768) * 863);

      const zoom = container!.querySelector<HTMLButtonElement>('[aria-label="Zoom in waveform"]')!;
      for (let click = 0; click < 9; click++) act(() => zoom.click());
      const pan = container!.querySelector<HTMLInputElement>('[aria-label="Waveform pan"]')!;
      act(() => setInputValue(pan, String(Number(pan.max) / 2)));
      const deep = read();
      expect(deep.length).toBeGreaterThan(1);
      expect(deep.length).toBeLessThanOrEqual(19);
      expect(deep[0]!.beat).toBeGreaterThan(8192);
      expect(deep.at(-1)!.beat - deep[0]!.beat).toBeLessThan(2049);
      expect(deep.every(({ px }) => px >= -0.001 && px <= 863.001)).toBe(true);
    } finally {
      window.ResizeObserver = previous;
    }
  });

  it('rejects out-of-bounds or fade-exceeding Duration edits inline without dispatching invalid patches', () => {
    const onPatch = vi.fn();

    // 1. Bounded Sync clip extending beyond recording end (0..5s @ 120 BPM = max 10 beats)
    const syncDoc = createDoc({
      fileStartTime: 0,
      audioDuration: 5,
      fadeIn: 0,
      fadeOut: 0,
      durationBeats: 8,
      excerpt: { mode: 'sync', sourceBpm: 120, endSeconds: 4 },
    });
    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={syncDoc} onPatch={onPatch} />);
    });

    const editorDuration = container!.querySelector<HTMLInputElement>(
      'input[aria-label="Duration"]',
    )!;
    act(() => {
      setInputValue(editorDuration, '12');
      editorDuration.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    });
    expect(onPatch).not.toHaveBeenCalled();
    expect(container!.querySelector('[role="alert"]')?.textContent).toContain(
      'Duration cannot exceed remaining recording (10 beats)',
    );
    act(() => {
      editorDuration.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    });
    expect(editorDuration.value).toBe('8');

    // Float-epsilon overshoot on extending back to full recording (10.0000004 beats) snaps cleanly
    act(() => {
      setInputValue(editorDuration, '10.0000004');
      editorDuration.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    });
    expect(onPatch).toHaveBeenCalledWith(
      {
        type: 'editAudioClipTiming',
        target: baseTarget,
        edit: { kind: 'excerpt', startSeconds: 0, endSeconds: 5 },
      },
      { label: 'Trim Audio Clip' },
    );

    // 2. Bounded Original clip extending beyond remaining recording in ScoreObjectPropertiesForm
    onPatch.mockClear();
    const originalDoc = createDoc({
      fileStartTime: 1,
      audioDuration: 5,
      fadeIn: 0,
      fadeOut: 0,
      excerpt: { mode: 'original', endSeconds: 3 },
    });
    originalDoc.shared.subjectiveDuration = { value: 2, timeBase: 'SECONDS', displayText: '2.0' };
    act(() => {
      root!.render(<ScoreObjectPropertiesForm document={originalDoc} onPatch={onPatch} />);
    });

    const propsInputs = Array.from(
      container!.querySelectorAll<HTMLInputElement>('input[type="text"]'),
    );
    const propsDuration = propsInputs[2]!;
    act(() => {
      setInputValue(propsDuration, '6');
      propsDuration.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    });
    expect(onPatch).not.toHaveBeenCalled();
    expect(container!.querySelector('[role="alert"]')?.textContent).toContain(
      'Duration cannot exceed remaining recording (4 s)',
    );

    // 3. Duration shorter than fadeIn + fadeOut shows fade error
    const fadeDoc = createDoc({
      fileStartTime: 0,
      audioDuration: 5,
      fadeIn: 1.5,
      fadeOut: 1.5,
      excerpt: { mode: 'original', endSeconds: 4 },
    });
    fadeDoc.shared.subjectiveDuration = { value: 4, timeBase: 'SECONDS', displayText: '4.0' };
    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={fadeDoc} onPatch={onPatch} />);
    });
    const fadeDurationInput = container!.querySelector<HTMLInputElement>(
      'input[aria-label="Duration"]',
    )!;
    act(() => {
      setInputValue(fadeDurationInput, '2');
      fadeDurationInput.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }),
      );
    });
    expect(onPatch).not.toHaveBeenCalled();
    expect(container!.querySelector('[role="alert"]')?.textContent).toContain(
      'Shorten the fades to fit this duration.',
    );

    // 4. Optimistic rightEdge update syncs subjectiveDuration & endSeconds across panels
    const next = applyPatchToDocument(syncDoc, {
      type: 'editAudioClipTiming',
      target: baseTarget,
      edit: { kind: 'rightEdge', beat: 6 },
    });
    expect(next.shared.subjectiveDuration.value).toBe(6);
    expect(next.editor.kind === 'audioClip' && next.editor.excerpt?.endSeconds).toBeCloseTo(3);
  });

  it('uses unrounded canonical endSeconds when 4-decimal endDraft rounds up past audioDuration', () => {
    const exactDuration = 1.3115646258503401; // rounds to '1.3116' > exactDuration
    const onPatch = vi.fn();
    const doc = createDoc({
      audioDuration: exactDuration,
      fileStartTime: 0,
      fadeIn: 0,
      fadeOut: 0,
      excerpt: { mode: 'sync', sourceBpm: 120, endSeconds: exactDuration },
    });

    act(() => {
      root!.render(<AudioClipScoreObjectEditor document={doc} onPatch={onPatch} />);
    });

    const sourceEndInput = container!.querySelector<HTMLInputElement>('input[name="sourceEnd"]')!;
    expect(sourceEndInput.value).toBe('1.3116');

    // Blurring untouched rounded sourceEnd is a no-op with no error
    act(() => {
      triggerBlur(sourceEndInput);
    });
    expect(onPatch).not.toHaveBeenCalled();
    expect(container!.querySelector('[role="alert"]')).toBeNull();

    // Fitting to 4 beats succeeds using the exact canonical endSeconds
    const beatsInput = container!.querySelector<HTMLInputElement>('input[name="beats"]')!;
    act(() => {
      setInputValue(beatsInput, '4');
      beatsInput.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    });
    expect(container!.querySelector('[role="alert"]')).toBeNull();
    expect(onPatch).toHaveBeenCalledWith(
      {
        type: 'editAudioClipTiming',
        target: baseTarget,
        edit: {
          kind: 'fitBeats',
          beats: 4,
          startSeconds: 0,
          endSeconds: exactDuration,
          mode: 'sync',
        },
      },
      { label: 'Fit Audio Clip to Beats' },
    );

    // Editing sourceStart also preserves exact canonical endSeconds
    onPatch.mockClear();
    const sourceStartInput = container!.querySelector<HTMLInputElement>(
      'input[name="sourceStart"]',
    )!;
    act(() => {
      setInputValue(sourceStartInput, '0.1');
      sourceStartInput.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    });
    expect(container!.querySelector('[role="alert"]')).toBeNull();
    expect(onPatch).toHaveBeenCalledWith(
      {
        type: 'editAudioClipTiming',
        target: baseTarget,
        edit: {
          kind: 'excerpt',
          startSeconds: 0.1,
          endSeconds: exactDuration,
        },
      },
      { label: 'Trim Audio Clip' },
    );
  });
});

describe('AudioClip Patch Application with TimeContext parity', () => {
  it('automatically clamps subjective duration when looping is toggled off and duration exceeds available file duration', () => {
    const data = new BlueData();
    data.getScore().length = 0;
    const alg = new TrackLayerGroup();
    const layer = new TrackLayer();
    const clip = new AudioClip();
    clip.setName('Test Clip');
    clip.setAudioFile('sound.wav');
    clip.setAudioDuration(5.0);
    clip.setFileStartTime(1.0);
    clip.setSubjectiveDuration(TimeDuration.beats(10.0));
    clip.setLooping(null, true);
    layer.push(clip);
    alg.push(layer);
    data.getScore().push(alg);

    const target = {
      selectionId: 'sobj-0-0',
      selectedObjectType: 'AudioClip',
      editorObjectType: 'AudioClip',
      ownerKind: 'timeline' as const,
      displayContext: 'timeline' as const,
      location: { rootGroupIndex: 0, containerPath: [], layerIndex: 0, objectIndex: 0 },
      supportsTimeBehavior: false,
      supportsRepeatPoint: false,
      supportsNoteProcessorChain: false,
    };

    expect(clip.isLooping()).toBe(true);
    expect(clip.getSubjectiveDuration().toBeats(data.getScore().getTimeContext())).toBe(10.0);

    applyProjectDocumentPatch(data, {
      score: {
        type: 'updateTypeSpecificEditor',
        target,
        patch: { looping: false },
      },
    });

    expect(clip.isLooping()).toBe(false);
    expect(clip.getSubjectiveDuration().toBeats(data.getScore().getTimeContext())).toBe(4.0);
  });

  it('converts the loop-off limit from seconds and preserves the duration time base', () => {
    const context = new TimeContext();
    context.getTempoMap().setTempo(120);
    context.getTempoMap().setEnabled(true);

    const clip = new AudioClip();
    clip.setAudioDuration(5.0);
    clip.setFileStartTime(1.0);
    clip.setSubjectiveDuration(TimeDuration.seconds(8.0));
    clip.setLooping(context, true);
    clip.setLooping(context, false);

    expect(clip.getSubjectiveDuration().getTimeBase()).toBe(TimeBase.SECONDS);
    expect(clip.getSubjectiveDuration().toSeconds(context)).toBe(4.0);
  });
});

describe('AudioClipScoreObjectEditor — Transient playback head & audible revision mapping', () => {
  let container: HTMLDivElement | null = null;
  let root: Root | null = null;
  let prevResizeObserver: typeof window.ResizeObserver;
  let onPlaybackStatus: ((status: ClipPlaybackStatus) => void) | undefined;

  const clipsTarget = {
    selectionId: 'clip-0',
    selectedObjectType: 'AudioClip',
    editorObjectType: 'AudioClip',
    ownerKind: 'clips' as const,
    displayContext: 'clips' as const,
    clips: {
      sceneId: 'scene-1',
      groupId: 'group-1',
      trackId: 'track-1',
      clipId: 'clip-0',
    },
    supportsTimeBehavior: false,
    supportsRepeatPoint: false,
    supportsNoteProcessorChain: false,
  };

  const makeClipsDoc = (
    overrides: Record<string, unknown> = {},
  ): ScoreObjectEditorDocumentSnapshot => ({
    target: clipsTarget,
    shared: {
      target: clipsTarget,
      name: 'Bin Loop',
      startTime: { value: 0, timeBase: 'BEATS', displayText: '0.0000' },
      subjectiveDuration: { value: 2, timeBase: 'BEATS', displayText: '2.0000' },
    },
    editor: {
      kind: 'audioClip',
      target: clipsTarget,
      audioFile: 'samples/loop.wav',
      numChannels: 2,
      audioDuration: 4,
      fileStartTime: 0.5,
      excerpt: { mode: 'original', endSeconds: 2.5 },
      fadeIn: 0,
      fadeInType: 'LINEAR',
      fadeOut: 0,
      fadeOutType: 'LINEAR',
      looping: true,
      gainDb: 0,
      transposeSemitones: 0,
      detuneCents: 0,
      reverse: false,
      invertPolarity: false,
      channelMode: 'stereo',
      ...overrides,
    },
    timeContext: {
      meterEntries: [{ measure: 1, numBeats: 4, beatLength: 4 }],
      tempoEnabled: false,
      initialTempo: 60,
      sampleRate: 48000,
    },
  });

  beforeEach(() => {
    container = document.createElement('div');
    document.body.appendChild(container);
    root = createRoot(container);
    prevResizeObserver = window.ResizeObserver;
    window.ResizeObserver = class {
      constructor(private callback: ResizeObserverCallback) {}
      observe(target: Element) {
        this.callback(
          [{ target, contentRect: { width: 400, height: 160 } } as ResizeObserverEntry],
          this as unknown as ResizeObserver,
        );
      }
      disconnect() {}
    } as typeof ResizeObserver;
    useProjectStore.getState().setProjectInfo({
      ...createEmptyProjectEditorSnapshot(),
      documentId: 'doc-1',
      sessionId: 7,
      filePath: '/tmp/project.blue',
      loaded: true,
    });
  });

  afterEach(() => {
    if (root && container) {
      act(() => {
        root!.unmount();
      });
    }
    if (container && container.parentNode) {
      container.parentNode.removeChild(container);
    }
    window.ResizeObserver = prevResizeObserver;
    clearWaveformCache();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    useProjectStore.getState().clearProject();
    onPlaybackStatus = undefined;
    container = null;
    root = null;
  });

  it.each(['after', 'before'])('retries Preview %s the shared refusal', async (order) => {
    const early = order === 'before';
    const status = {
      sequence: '1',
      available: true,
      fence: {
        documentId: 'doc-1',
        sessionId: 7,
        documentRevision: 0,
        generation: '9',
        runToken: '0',
        appliedRevision: '0',
        trackIntents: {},
      },
      desired: 'renderOnPlay',
      effective: 'renderOnPlay',
      readiness: 'off',
      transport: 'stopped',
      scoreParticipating: false,
      tracks: [],
    } as const satisfies SharedPlaybackStatus;
    const rejected = {
      ok: false as const,
      reason: 'This orchestra requires separate Clips playback.',
      standaloneRetry: {
        status: {
          ...status,
          sequence: '2',
          readiness: 'failed' as const,
          fence: { ...status.fence, trackIntents: { 'track-1': '1' } },
        },
        trackIds: ['track-1'],
      },
    };
    const reply = Promise.withResolvers<typeof rejected>();
    const request = vi.fn(async () => (early ? reply.promise : rejected));
    let push: ((status: SharedPlaybackStatus) => void) | undefined;
    const standalone = vi.fn(async () => ({ ok: true }));
    const notify = vi.spyOn(toast, 'error');
    const dismiss = vi.spyOn(toast, 'dismiss');
    vi.stubGlobal('blueAPI', {
      getSharedPlaybackStatus: async () => status,
      onSharedPlaybackStatus: (listener: typeof push) => {
        push = listener;
        return () => {};
      },
      requestSharedPlayback: request,
      requestClipPlayback: standalone,
    });
    try {
      await act(async () =>
        root!.render(<AudioClipScoreObjectEditor document={makeClipsDoc()} onPatch={() => {}} />),
      );
      const preview = container!.querySelector<HTMLButtonElement>(
        'button[aria-label="Preview Audio Clip"]',
      )!;
      await act(async () => preview.click());
      expect(request).toHaveBeenCalledOnce();
      expect(standalone).not.toHaveBeenCalled();
      if (early) {
        act(() => push?.(rejected.standaloneRetry.status));
      } else {
        expect(notify).toHaveBeenCalledExactlyOnceWith(
          'Clips did not launch',
          expect.objectContaining({ description: 'Launch again to play Clips separately.' }),
        );
      }
      expect(container!.querySelector('[role="alert"]')).toBeNull();
      await act(async () => preview.click());
      expect(request).toHaveBeenCalledOnce();
      expect(standalone).toHaveBeenCalledExactlyOnceWith({
        documentId: 'doc-1',
        sessionId: 7,
        revision: 0,
        type: 'launch-clip',
        sceneId: 'scene-1',
        clipId: 'clip-0',
      });
      if (early) {
        await act(async () => reply.resolve(rejected));
        expect(notify).not.toHaveBeenCalled();
      } else {
        expect(dismiss).toHaveBeenCalledExactlyOnceWith(notify.mock.results[0]!.value);
      }
    } finally {
      notify.mockRestore();
      dismiss.mockRestore();
    }
  });

  it.each(['renderOnPlay', 'alwaysOn'] as const)(
    'launches and stops the displayed bin through the shared Score owner in %s',
    async (lifetime) => {
      let push: (status: SharedPlaybackStatus) => void = () => {};
      const fence = {
        documentId: 'doc-1',
        sessionId: 7,
        documentRevision: 0,
        generation: '9',
        runToken: '13',
        appliedRevision: '17',
        trackIntents: { 'track-1': '24' },
      };
      const status: SharedPlaybackStatus = {
        sequence: '1',
        available: true,
        fence,
        desired: lifetime,
        effective: lifetime,
        readiness: 'ready',
        transport: 'playing',
        scoreParticipating: true,
        tracks: [{ trackId: 'track-1', source: 'score' }],
      };
      const shared = vi.fn(async () => ({ ok: true }));
      const standalone = vi.fn(async () => ({ ok: true }));
      vi.stubGlobal('blueAPI', {
        getSharedPlaybackStatus: async () => status,
        onSharedPlaybackStatus: (listener: typeof push) => {
          push = listener;
          return () => {};
        },
        requestSharedPlayback: shared,
        requestClipPlayback: standalone,
      });
      window.blueAPI = globalThis.window.blueAPI;
      await act(async () =>
        root!.render(<AudioClipScoreObjectEditor document={makeClipsDoc()} onPatch={() => {}} />),
      );
      const button = container!.querySelector<HTMLButtonElement>(
        'button[aria-label="Preview Audio Clip"]',
      )!;
      await act(async () => button.click());
      expect(shared).toHaveBeenLastCalledWith({
        ...fence,
        type: 'launch',
        sceneId: 'scene-1',
        clipId: 'clip-0',
      });
      expect(standalone).not.toHaveBeenCalled();
      const currentFence = { ...fence, appliedRevision: '18', trackIntents: { 'track-1': '25' } };
      act(() =>
        push({
          ...status,
          sequence: '2',
          fence: currentFence,
          tracks: [
            {
              trackId: 'track-1',
              source: 'clip',
              sceneId: 'scene-1',
              clipId: 'clip-0',
              instanceId: '18446744073709551610',
            },
          ],
        }),
      );
      expect(button.getAttribute('aria-pressed')).toBe('true');
      await act(async () => button.click());
      expect(shared).toHaveBeenLastCalledWith({
        ...currentFence,
        type: 'stop-clip',
        trackId: 'track-1',
        clipId: 'clip-0',
        instanceId: '18446744073709551610',
      });
      expect(standalone).not.toHaveBeenCalled();
      act(() =>
        push({ ...status, sequence: '3', readiness: 'failed', transport: 'stopped', tracks: [] }),
      );
      await act(async () => button.click());
      expect(standalone).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'launch-clip', sceneId: 'scene-1', clipId: 'clip-0' }),
      );
      expect(shared).toHaveBeenCalledTimes(2);
    },
  );

  it('tracks audible revision across loop wrap while preserving edit cursor and zoom, and hides on relink/stale/v5/EOF/offscreen/teardown', async () => {
    vi.useFakeTimers();
    let mediaIdentity = 'media-a';
    const getAudioFileMetadata = vi.fn(async () => ({
      sampleRate: 48000,
      channels: 2,
      durationSeconds: 4,
      mediaIdentity,
    }));
    vi.stubGlobal('blueAPI', {
      getAudioFileMetadata,
      requestClipPlayback: vi.fn(async () => ({ ok: true })),
      getClipPlaybackStatus: async () => ({
        documentId: null,
        sessionId: 7,
        performanceId: null,
        sequence: 0,
        playingClipIds: [],
      }),
      onClipPlaybackStatus: (listener: (status: ClipPlaybackStatus) => void) => {
        onPlaybackStatus = listener;
        return () => {
          onPlaybackStatus = undefined;
        };
      },
    });
    // Ensure jsdom window.blueAPI mirrors global stub.
    window.blueAPI = globalThis.window.blueAPI;

    const onPatch = vi.fn();
    await act(async () => {
      root!.render(<AudioClipScoreObjectEditor document={makeClipsDoc()} onPatch={onPatch} />);
    });
    await act(async () => {});
    expect(getAudioFileMetadata).toHaveBeenCalled();

    // Push Sync forward pass (audibleRevision 1, [0.5, 2.5), phase = 0.5 -> 1.5 s -> 150px on 400px/4s)
    const playbackNow = () => window.performance.timeOrigin + window.performance.now();
    const firstPass: ClipPlaybackStatus = {
      documentId: 'doc-1',
      sessionId: 7,
      performanceId: 'perf-1',
      sequence: 1,
      playingClipIds: ['clip-0'],
      timing: {
        mode: 'precise',
        sampleRate: 48000,
        observationFrame: 48000,
        observedAtMonotonicMs: playbackNow(),
      },
      instances: [
        {
          instanceId: '1',
          sceneId: 'scene-1',
          groupId: 'group-1',
          trackId: 'track-1',
          clipId: 'clip-0',
          state: 'active',
          audibleRevision: '1',
          phaseFrames: 48000,
          cycleFrames: 96000,
          audioSource: {
            mediaIdentity: 'media-a',
            sourceSampleRate: 48000,
            sourceFrames: 192000,
            readerMode: 'prepared-excerpt',
            excerptStartSeconds: 0.5,
            excerptEndSeconds: 2.5,
            fileStartTime: 0.5,
            looping: true,
            reverse: false,
            preparedOutputFrames: 96000,
          },
        },
      ],
      clockRunning: true,
      preparing: false,
    };
    act(() => onPlaybackStatus?.(firstPass));

    const editCursor = () => container!.querySelector<HTMLElement>('[data-waveform-cursor="true"]');
    const playhead = () => container!.querySelector<HTMLElement>('[data-playback-head="true"]');
    expect(editCursor()?.style.left).toBe('50px'); // 0.5 s / 4 s * 400px
    expect(Number.parseFloat(playhead()!.style.left)).toBeCloseTo(150, 1);

    const visibility = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    try {
      act(() => document.dispatchEvent(new Event('visibilitychange')));
      expect(playhead()).toBeNull();
      act(() => {
        vi.advanceTimersByTime(50);
      });
      visibility.mockReturnValue('visible');
      act(() => document.dispatchEvent(new Event('visibilitychange')));
      expect(playhead()).toBeNull();
      act(() => onPlaybackStatus?.({ ...firstPass, sequence: 2, preparing: false }));
      expect(playhead()).toBeNull();
      act(() => {
        vi.advanceTimersByTime(1);
      });
      act(() =>
        onPlaybackStatus?.({
          ...firstPass,
          sequence: 3,
          timing: {
            ...firstPass.timing!,
            observationFrame: 48064,
            observedAtMonotonicMs: playbackNow(),
          },
        }),
      );
      expect(Number.parseFloat(playhead()!.style.left)).toBeCloseTo(150, 1);
    } finally {
      visibility.mockRestore();
    }

    // Zoom in to 1.5x while keeping playhead visible (0..2.667 s -> 1.5 s = 225px) and verify edit cursor + zoom remain intact.
    await act(async () => {
      container!.querySelector<HTMLButtonElement>('button[aria-label="Zoom in waveform"]')?.click();
    });
    expect(Number.parseFloat(editCursor()!.style.left)).toBeCloseTo(75, 1); // 0.5 / (4 / 1.5) * 400
    expect(Number.parseFloat(playhead()!.style.left)).toBeCloseTo(225, 1);

    // Trim edited document to [0.5, 3.5) BEFORE wrap while audibleRevision 1 [0.5, 2.5) is still sounding.
    await act(async () => {
      root!.render(
        <AudioClipScoreObjectEditor
          document={makeClipsDoc({ excerpt: { mode: 'sync', sourceBpm: 120, endSeconds: 3.5 } })}
          onPatch={onPatch}
        />,
      );
    });
    // Still follows old audibleRevision 1 at 1.5 s (225px) until wrap!
    expect(Number.parseFloat(playhead()!.style.left)).toBeCloseTo(225, 1);

    // Wrap adopts audibleRevision 2 ([0.5, 3.5), reverse, phase 0 -> last frame (168000 - 1)/48000 = 3.499979 s -> offscreen > 2.667 s!).
    act(() =>
      onPlaybackStatus?.({
        documentId: 'doc-1',
        sessionId: 7,
        performanceId: 'perf-1',
        sequence: 4,
        playingClipIds: ['clip-0'],
        timing: {
          mode: 'precise',
          sampleRate: 48000,
          observationFrame: 96000,
          observedAtMonotonicMs: playbackNow(),
        },
        instances: [
          {
            instanceId: '1',
            sceneId: 'scene-1',
            groupId: 'group-1',
            trackId: 'track-1',
            clipId: 'clip-0',
            state: 'active',
            audibleRevision: '2',
            phaseFrames: 0,
            cycleFrames: 144000,
            audioSource: {
              mediaIdentity: 'media-a',
              sourceSampleRate: 48000,
              sourceFrames: 192000,
              readerMode: 'prepared-excerpt',
              excerptStartSeconds: 0.5,
              excerptEndSeconds: 3.5,
              fileStartTime: 0.5,
              looping: true,
              reverse: true,
              preparedOutputFrames: 144000,
            },
          },
        ],
        clockRunning: true,
        preparing: false,
      }),
    );
    // Offscreen at 1.5x zoom (3.5 s > 2.667 s visible span) -> hidden!
    expect(playhead()).toBeNull();

    // Reset zoom back to 1x -> visible at ~350px (last frame of [0.5, 3.5)).
    await act(async () => {
      container!
        .querySelector<HTMLButtonElement>('button[aria-label="Reset waveform zoom"]')
        ?.click();
    });
    expect(Number.parseFloat(playhead()!.style.left)).toBeCloseTo(((168000 - 1) / 192000) * 400, 1);

    // Starting legacy reverse keeps the first output frame inside the original waveform.
    const reverseLegacy: ClipPlaybackStatus = {
      documentId: 'doc-1',
      sessionId: 7,
      performanceId: 'perf-1',
      sequence: 5,
      playingClipIds: ['clip-0'],
      timing: {
        mode: 'precise',
        sampleRate: 48000,
        observationFrame: 120000,
        observedAtMonotonicMs: playbackNow(),
      },
      instances: [
        {
          instanceId: '1',
          sceneId: 'scene-1',
          groupId: 'group-1',
          trackId: 'track-1',
          clipId: 'clip-0',
          state: 'active',
          audibleRevision: '3',
          phaseFrames: 0,
          cycleFrames: 192000,
          audioSource: {
            mediaIdentity: 'media-a',
            sourceSampleRate: 48000,
            sourceFrames: 192000,
            readerMode: 'prepared-legacy',
            fileStartTime: 0,
            looping: false,
            reverse: true,
            preparedOutputFrames: 192000,
          },
        },
      ],
      clockRunning: true,
      preparing: false,
    };
    act(() => onPlaybackStatus?.(reverseLegacy));
    expect(Number.parseFloat(playhead()!.style.left)).toBeLessThan(400);
    expect(Number.parseFloat(playhead()!.style.left)).toBeCloseTo((191999 / 192000) * 400, 3);

    // A start offset makes the derivative reach silent EOF before the cycle ends.
    const [audible] = reverseLegacy.instances!;
    act(() =>
      onPlaybackStatus?.({
        ...reverseLegacy,
        sequence: 6,
        timing: { ...reverseLegacy.timing!, observationFrame: 120064 },
        instances: [
          {
            ...audible!,
            phaseFrames: 120000,
            audioSource: { ...audible!.audioSource!, fileStartTime: 1.5 },
          },
        ],
      }),
    );
    expect(playhead()).toBeNull();

    // Relink changes mediaIdentity to 'media-b' while audioSource still reports 'media-a' -> hidden!
    mediaIdentity = 'media-b';
    await act(async () => {
      root!.render(
        <AudioClipScoreObjectEditor
          document={makeClipsDoc({ audioFile: 'samples/relinked.wav' })}
          onPatch={onPatch}
        />,
      );
    });
    await act(async () => {});
    expect(getAudioFileMetadata).toHaveBeenCalledWith('samples/relinked.wav', 'clip');
    act(() =>
      onPlaybackStatus?.({
        documentId: 'doc-1',
        sessionId: 7,
        performanceId: 'perf-1',
        sequence: 7,
        playingClipIds: ['clip-0'],
        timing: {
          mode: 'precise',
          sampleRate: 48000,
          observationFrame: 125000,
          observedAtMonotonicMs: playbackNow(),
        },
        instances: [
          {
            instanceId: '1',
            sceneId: 'scene-1',
            groupId: 'group-1',
            trackId: 'track-1',
            clipId: 'clip-0',
            state: 'active',
            audibleRevision: '4',
            phaseFrames: 24000,
            cycleFrames: 96000,
            audioSource: {
              mediaIdentity: 'media-a',
              sourceSampleRate: 48000,
              sourceFrames: 192000,
              readerMode: 'direct-excerpt',
              excerptStartSeconds: 0.5,
              excerptEndSeconds: 2.5,
              fileStartTime: 0.5,
              looping: true,
              reverse: false,
            },
          },
        ],
        clockRunning: true,
        preparing: false,
      }),
    );
    expect(playhead()).toBeNull();

    // Matching 'media-b' shows head, then v5-fallback / stale / bin switch hide it!
    act(() =>
      onPlaybackStatus?.({
        documentId: 'doc-1',
        sessionId: 7,
        performanceId: 'perf-1',
        sequence: 8,
        playingClipIds: ['clip-0'],
        timing: {
          mode: 'precise',
          sampleRate: 48000,
          observationFrame: 130000,
          observedAtMonotonicMs: playbackNow(),
        },
        instances: [
          {
            instanceId: '1',
            sceneId: 'scene-1',
            groupId: 'group-1',
            trackId: 'track-1',
            clipId: 'clip-0',
            state: 'active',
            audibleRevision: '5',
            phaseFrames: 24000, // 0.5 + 0.5 = 1.0 s -> 100px
            cycleFrames: 96000,
            audioSource: {
              mediaIdentity: 'media-b',
              sourceSampleRate: 48000,
              sourceFrames: 192000,
              readerMode: 'direct-excerpt',
              excerptStartSeconds: 0.5,
              excerptEndSeconds: 2.5,
              fileStartTime: 0.5,
              looping: true,
              reverse: false,
            },
          },
        ],
        clockRunning: true,
        preparing: false,
      }),
    );
    expect(Number.parseFloat(playhead()!.style.left)).toBeCloseTo(100, 1);

    // v5-fallback hides head
    act(() =>
      onPlaybackStatus?.({
        documentId: 'doc-1',
        sessionId: 7,
        performanceId: 'perf-1',
        sequence: 9,
        playingClipIds: ['clip-0'],
        timing: {
          mode: 'v5-fallback',
          sampleRate: 48000,
          observationFrame: 0,
          observedAtMonotonicMs: playbackNow(),
          reason: 'Fallback',
        },
        clockRunning: true,
        preparing: false,
      }),
    );
    expect(playhead()).toBeNull();

    // Opening another bin clears head
    act(() =>
      onPlaybackStatus?.({
        documentId: 'doc-1',
        sessionId: 7,
        performanceId: 'perf-1',
        sequence: 10,
        playingClipIds: ['clip-0'],
        timing: {
          mode: 'precise',
          sampleRate: 48000,
          observationFrame: 140000,
          observedAtMonotonicMs: playbackNow(),
        },
        instances: [
          {
            instanceId: '1',
            sceneId: 'scene-1',
            groupId: 'group-1',
            trackId: 'track-1',
            clipId: 'clip-0',
            state: 'active',
            audibleRevision: '6',
            phaseFrames: 24000,
            cycleFrames: 96000,
            audioSource: {
              mediaIdentity: 'media-b',
              sourceSampleRate: 48000,
              sourceFrames: 192000,
              readerMode: 'direct-excerpt',
              excerptStartSeconds: 0.5,
              excerptEndSeconds: 2.5,
              fileStartTime: 0.5,
              looping: true,
              reverse: false,
            },
          },
        ],
        clockRunning: true,
        preparing: false,
      }),
    );
    expect(playhead()).toBeTruthy();

    await act(async () => {
      root!.render(
        <AudioClipScoreObjectEditor
          document={{
            ...makeClipsDoc({ audioFile: 'samples/relinked.wav' }),
            target: {
              ...clipsTarget,
              selectionId: 'clip-other',
              clips: { ...clipsTarget.clips, clipId: 'clip-other' },
            },
          }}
          onPatch={onPatch}
        />,
      );
    });
    expect(playhead()).toBeNull();

    // ScoreObjectEditorPanel export check
    expect(ScoreObjectEditorPanel).toBeTypeOf('function');
  });
});
