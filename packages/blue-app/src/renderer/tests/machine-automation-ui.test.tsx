// @vitest-environment jsdom

import {
  BlueData,
  BSBKnob,
  Machine,
  PolyObject,
  SoundLayer,
  TimeDuration,
  TimePosition,
} from '@blue/data';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vite-plus/test';
import type { SharedPlaybackStatus } from '../../shared/clip-playback';
import {
  createScoreObjectEditorDocument,
  type ScoreObjectEditorTargetSnapshot,
} from '../../shared/project-editor';
import {
  MachineAutomationEnvelope,
  MachineInterface,
} from '../components/workbench/panels/score-object/editors/MachineAutomationControls';
import { applyPatchToDocument } from '../components/workbench/panels/score-object/score-object-document-reducer';
import { HostDocumentContext } from '../hooks/use-host-document';
import { usePlaybackStore } from '../stores/playback-store';
import { useProjectStore } from '../stores/project-store';

(
  globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

it('displays the current local Machine phase and inserts an automation point at that phase', async () => {
  const target: ScoreObjectEditorTargetSnapshot = {
    selectionId: 'machine-0',
    selectedObjectType: 'Machine',
    editorObjectType: 'Machine',
    ownerKind: 'timeline',
    displayContext: 'timeline',
    location: { rootGroupIndex: 0, containerPath: [], layerIndex: 0, objectIndex: 0 },
    supportsTimeBehavior: true,
    supportsRepeatPoint: true,
    supportsNoteProcessorChain: true,
  };
  const machine = new Machine();
  machine.setStartTime(TimePosition.beats(2));
  machine.setSubjectiveDuration(TimeDuration.beats(8));
  const template = machine.getBlueSynthBuilder();
  template.getGraphicInterface().setEditEnabled(false);
  const knob = new BSBKnob();
  knob.id = 'gain-knob';
  knob.objectName = 'gain';
  template.getGraphicInterface().getRootGroup().addChild(knob);
  const gain = template.getParameters()[0]!;
  gain.setAutomationEnabled(true);
  gain.setPoints([
    { time: 0, value: 0 },
    { time: 1, value: 1 },
  ]);
  const data = new BlueData();
  const group = new PolyObject();
  const layer = new SoundLayer();
  layer.push(machine);
  group.push(layer);
  data.getScore().splice(0, data.getScore().length, group);
  const editorDocument = createScoreObjectEditorDocument(data, { target })!;
  if (editorDocument.editor.kind !== 'machine') throw new Error('Expected a Machine');
  const editor = editorDocument.editor;
  const tool = { ...editor.bsbInstrument, automationParameters: editor.automationParameters };
  const project = useProjectStore.getState();
  const playback = usePlaybackStore.getState();
  const status: SharedPlaybackStatus = {
    sequence: '1',
    available: true,
    fence: {
      documentId: 'machine-project',
      sessionId: 1,
      documentRevision: 1,
      generation: '1',
      runToken: '1',
      appliedRevision: '1',
    },
    transport: 'playing',
    readiness: 'ready',
    desired: 'renderOnPlay',
    effective: 'renderOnPlay',
    scoreParticipating: true,
    positionBeat: 4,
    tracks: [],
  };
  useProjectStore.setState({ documentId: 'machine-project', sessionId: 1 });
  usePlaybackStore.setState({ sharedPlaybackStatus: status, isAuditioning: false });

  const host = document.createElement('div');
  document.body.appendChild(host);
  const root = createRoot(host);
  let edited = editorDocument;
  const onPatch = vi.fn<React.ComponentProps<typeof MachineInterface>['onBsbInterfacePatch']>(
    (patch, _metadata, automationPhase) => {
      edited = applyPatchToDocument(edited, {
        type: 'updateTypeSpecificEditor',
        target,
        patch: { machine: { type: 'bsbInterface', patch, automationPhase } },
      });
    },
  );
  try {
    await act(async () =>
      root.render(
        <HostDocumentContext.Provider value={document}>
          <MachineInterface
            document={editorDocument}
            instrument={tool}
            onBsbInterfacePatch={onPatch}
          />
          <MachineAutomationEnvelope
            document={editorDocument}
            parameters={editor.automationParameters}
            onAutomationPatch={vi.fn()}
          />
        </HostDocumentContext.Provider>,
      ),
    );
    const slider = host.querySelector('[role="slider"]')!;
    expect(slider.getAttribute('aria-valuenow')).toBe('0.25');
    const cursor = host.querySelector('[data-testid="automation-playhead"]')!;
    const oldX = Number(cursor.getAttribute('x1'));
    expect(Number(cursor.getAttribute('y2'))).toBeGreaterThan(Number(cursor.getAttribute('y1')));
    await act(async () =>
      usePlaybackStore.setState({ sharedPlaybackStatus: { ...status, positionBeat: 6 } }),
    );
    expect(slider.getAttribute('aria-valuenow')).toBe('0.5');
    expect(Number(cursor.getAttribute('x1'))).toBeGreaterThan(oldX);

    await act(async () =>
      slider.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true })),
    );
    expect(onPatch).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'updateWidgetProperties', widgetId: knob.id }),
      expect.objectContaining({ phase: 'single' }),
      0.5,
    );
    if (edited.editor.kind !== 'machine') throw new Error('Expected edited Machine');
    expect(edited.editor.automationParameters[0]?.points[1]).toEqual({
      x: 0.5,
      y: expect.any(Number),
    });
    expect(edited.editor.automationParameters[0]?.points[1]?.y).toBeGreaterThan(0.5);
    expect(editor.automationParameters[0]?.points).toHaveLength(2);

    // Playback keeps moving while the same drag updates a single point.
    onPatch.mockClear();
    await act(async () =>
      slider.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, clientX: 10, clientY: 0 })),
    );
    await act(async () =>
      usePlaybackStore.setState({
        sharedPlaybackStatus: { ...status, positionBeat: 8 },
      }),
    );
    await act(async () => {
      window.dispatchEvent(new MouseEvent('mousemove', { clientX: 10, clientY: -10 }));
      window.dispatchEvent(new MouseEvent('mouseup'));
    });
    expect(onPatch.mock.calls.map(([, metadata, phase]) => [metadata?.phase, phase])).toEqual([
      ['begin', 0.5],
      ['update', 0.5],
      ['end', 0.5],
    ]);
    expect(edited.editor.automationParameters[0]?.points.map((p) => p.x)).toEqual([0, 0.5, 1]);

    await act(async () =>
      usePlaybackStore.setState({
        sharedPlaybackStatus: {
          ...status,
          audition: {
            available: true,
            sounding: {
              runToken: '2',
              requestId: '2',
              callerId: 'other',
              attemptId: 2,
              positionBeat: 7,
              target: { timelineIds: ['unrelated-machine'] },
            },
          },
        },
      }),
    );
    expect(host.querySelector('[data-testid="automation-playhead"]')).toBeNull();
    expect(slider.getAttribute('aria-valuenow')).toBe('0');
    // Standalone previews start at zero even for an object copied from beat two.
    await act(async () => {
      usePlaybackStore.setState({ sharedPlaybackStatus: { ...status, positionBeat: 6 } });
      root.render(
        <HostDocumentContext.Provider value={document}>
          <MachineInterface
            document={editorDocument}
            instrument={tool}
            onBsbInterfacePatch={onPatch}
            librarySessionId="preview"
          />
        </HostDocumentContext.Provider>,
      );
    });
    expect(host.querySelector('[role="slider"]')!.getAttribute('aria-valuenow')).toBe('0');
    await act(async () =>
      usePlaybackStore.setState({
        sharedPlaybackStatus: {
          ...status,
          audition: {
            available: true,
            sounding: {
              runToken: '3',
              requestId: '3',
              callerId: 'preview',
              attemptId: 3,
              positionBeat: 4,
              target: { librarySessionId: 'preview' },
            },
          },
        },
      }),
    );
    expect(host.querySelector('[role="slider"]')!.getAttribute('aria-valuenow')).toBe('0.5');
  } finally {
    act(() => root.unmount());
    host.remove();
    useProjectStore.setState(project);
    usePlaybackStore.setState(playback);
  }
});
