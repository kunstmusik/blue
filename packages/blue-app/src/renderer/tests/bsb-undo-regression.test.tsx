// @vitest-environment jsdom
import React, { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { toast } from 'sonner';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { BlueData, BlueSynthBuilder, BSBGroup, BSBKnob } from '@blue/data';
import { prepareBsbWidgetCreation } from '../../shared/bsb-widget-commands';
import type { BsbInterfacePatch } from '../../shared/project-editor';
import { ProjectSession } from '../../main/project-session';
import { ProjectHistory } from '../../main/project-history';
import { MockHistoryContext } from '../../main/project-history-test-support';
import { buildSoundBSBInstrumentSnapshot } from '../../shared/project-editor/snapshot-mixer-orchestra';
import { buildWidgetTreeSnapshot } from '../../shared/project-editor/bsb-widgets';
import type {
  InstrumentPatch,
  BlueSynthBuilderInstrumentSnapshot,
} from '../../shared/project-editor';
import type { ProjectDocumentCommitMetadata } from '../../shared/project-history';
import BSBInterfaceEditor from '../components/workbench/panels/orchestra/bsb/BSBInterfaceEditor';
import { createProjectPatchQueue } from '../stores/project-store/project-patch-queue';
import { applyBsbInterfacePatchToSnapshot } from '../stores/project-store/bsb-interface-snapshot';
import { useBsbClipboardStore } from '../stores/bsb-clipboard-store';
import { useProjectStore } from '../stores/project-store';
import * as projectStore from '../stores/project-store';
import {
  dispatchHistoryAction,
  executeProjectCommand,
  settleHistoryEditors,
} from '../lib/history-scope-router';

const { sessionId, documentId } = useProjectStore.getState();
let mounted: { root: Root; container: HTMLDivElement } | undefined;
let frames: Map<number, FrameRequestCallback>;
let nextFrame: number;

beforeEach(() => {
  frames = new Map();
  nextFrame = 0;
  vi.spyOn(window, 'requestAnimationFrame').mockImplementation((callback) => {
    frames.set(++nextFrame, callback);
    return nextFrame;
  });
  vi.spyOn(window, 'cancelAnimationFrame').mockImplementation((id) => {
    frames.delete(id);
  });
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
});
function unmountEditor() {
  if (!mounted) return;
  const { root, container } = mounted;
  mounted = undefined;
  act(() => root.unmount());
  container.remove();
}

afterEach(() => {
  unmountEditor();
  useProjectStore.setState({ sessionId, documentId });
  useBsbClipboardStore.getState().clearClipboard();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function frame() {
  act(() => {
    const callbacks = [...frames.values()];
    frames.clear();
    callbacks.forEach((callback) => callback(0));
  });
}

function fixture(endDispatch?: Promise<void>) {
  const data = new BlueData();
  const bsb = new BlueSynthBuilder();
  bsb.setBsbEditEnabled(true);
  bsb.setBsbGridSettings({ snapEnabled: false });
  const rootGroup = bsb.getGraphicInterface().getRootGroup();
  const panels = ['panel-a', 'panel-b'].map((id, index) => {
    const panel = new BSBGroup();
    panel.id = id;
    panel.groupName = id;
    panel.x = 10 + index * 200;
    panel.y = 20;
    rootGroup.addChild(panel);
    return panel;
  });
  const knob = new BSBKnob();
  knob.id = 'knob';
  knob.objectName = 'amp';
  knob.x = 10;
  knob.y = 15;
  panels[0].addChild(knob);
  data.getArrangement().addInstrument(bsb, '6');
  const session = new ProjectSession();
  session.replace(data);
  const history = new ProjectHistory({ session });
  history.checkpointSave();
  const context = new MockHistoryContext('bsb-undo');
  const documentId = session.read().documentId!;
  const currentBsb = () =>
    session.read().data!.getArrangement().getInstrumentById('6') as BlueSynthBuilder;
  const canonical = () => ({ ...buildSoundBSBInstrumentSnapshot(currentBsb()), assignmentId: '6' });
  let optimistic: BlueSynthBuilderInstrumentSnapshot = canonical();
  const errors: unknown[] = [];
  const submissions: ProjectDocumentCommitMetadata[] = [];
  const container = document.createElement('div');
  document.body.appendChild(container);
  const root = createRoot(container);
  mounted = { root, container };
  const queue = createProjectPatchQueue({
    commit: async (patches, options) => {
      submissions.push(options!.metadata!);
      const result = await history.commit(
        context.nextCommitRequest(
          documentId,
          session.read().revision,
          options?.metadata?.label ?? 'BSB',
          [...patches],
          options?.metadata,
        ),
      );
      if (result.status !== 'committed' && result.status !== 'unchanged')
        throw new Error(JSON.stringify(result));
      return result.receipt!;
    },
    fetchCanonicalSnapshot: async () => null,
    applyCanonicalSnapshot: () => {},
    setDirty: () => {},
    reportBackgroundError: (error) => {
      errors.push(error);
    },
    logRefreshError: (error) => {
      errors.push(error);
    },
  });
  queue.reset(session.read().sessionId);
  const dispatch = (patch: InstrumentPatch, metadata?: ProjectDocumentCommitMetadata) => {
    expect(metadata?.phase).toBeDefined();
    optimistic = structuredClone(optimistic);
    applyBsbInterfacePatchToSnapshot(optimistic, patch.bsbInterface!);
    queue.enqueue(
      { orchestra: { type: 'updateInstrument', assignmentId: '6', patch } },
      history.isDirty(),
      metadata,
    );
    if (mounted?.root === root) render();
    if (metadata?.phase === 'end') return endDispatch;
  };
  const render = () =>
    root.render(<BSBInterfaceEditor instrument={optimistic} onInstrumentPatch={dispatch} />);
  act(render);
  const flush = async () => {
    await act(async () => {
      await queue.flush();
    });
    expect(errors).toEqual([]);
  };
  const refresh = () => {
    optimistic = canonical();
    act(render);
  };
  const state = () => JSON.stringify(buildWidgetTreeSnapshot(currentBsb()));
  const widget = (id: string) => {
    const element = container.querySelector<HTMLElement>(`[data-widget-id="${id}"]`);
    expect(element).not.toBeNull();
    return element!;
  };
  const mouse = (target: EventTarget, type: string, clientX = 0, clientY = 0, shiftKey = false) => {
    act(() => {
      target.dispatchEvent(
        new MouseEvent(type, { bubbles: true, button: 0, clientX, clientY, shiftKey }),
      );
    });
  };
  const select = (id: string, shift = false) => mouse(widget(id), 'click', 0, 0, shift);
  const enter = (id: string) => {
    mouse(widget(id), 'dblclick');
    frame();
  };
  const key = (key: string, command = false) => {
    const canvas = container.querySelector<HTMLElement>(
      '[data-shortcut-scope="bsb-interface-canvas"]',
    )!;
    act(() => {
      canvas.focus();
      canvas.dispatchEvent(
        new KeyboardEvent('keydown', { bubbles: true, cancelable: true, key, ctrlKey: command }),
      );
    });
  };
  const navigateRoot = () => {
    const button = [...container.querySelectorAll('button')].find(
      (node) => node.textContent === 'Root',
    );
    expect(button).toBeDefined();
    mouse(button!, 'click');
    frame();
  };
  const undo = async () => {
    expect(
      (await history.undo(context.nextUndoRequest(documentId, session.read().revision))).status,
    ).toBe('committed');
    refresh();
  };
  const redo = async () => {
    expect(
      (await history.redo(context.nextRedoRequest(documentId, session.read().revision))).status,
    ).toBe('committed');
    refresh();
  };
  return {
    container,
    session,
    history,
    queue,
    canonical,
    currentBsb,
    flush,
    refresh,
    state,
    widget,
    mouse,
    select,
    enter,
    key,
    navigateRoot,
    undo,
    redo,
    submissions,
    dispatch,
    optimistic: () => optimistic,
    renderInstrument: (instrument: BlueSynthBuilderInstrumentSnapshot) => {
      optimistic = instrument;
      act(render);
    },
    context,
    documentId,
  };
}

describe('BSB editor → queue → canonical undo', () => {
  it.each(
    ['project', 'instrument', 'widget', 'removal'].flatMap((change) =>
      ['move', 'resize'].flatMap((kind) =>
        [false, true].flatMap((flushed) =>
          ['release', 'escape', 'blur', 'unmount'].map((terminal) => ({
            change,
            kind,
            flushed,
            terminal,
          })),
        ),
      ),
    ),
  )(
    'discards obsolete $kind after $change ($flushed flushed, $terminal) (T054)',
    async ({ change, kind, flushed, terminal }) => {
      const f = fixture();
      f.select('panel-a');
      const target =
        kind === 'move'
          ? f.widget('panel-a')
          : f.widget('panel-a').querySelector('[data-resize-edge="right"]')!;
      expect(target).toBeTruthy();
      f.mouse(target, 'mousedown', 10, 10);
      f.mouse(window, 'mousemove', 40, 40);
      if (flushed) {
        frame();
        await f.flush();
      }
      const before = f.submissions.length;
      const replacement = structuredClone(f.optimistic());
      if (change === 'project')
        act(() =>
          useProjectStore.setState({ sessionId: useProjectStore.getState().sessionId + 1 }),
        );
      if (change === 'instrument') replacement.widgetTree.gestureTargetId = 'new-instrument';
      if (change === 'widget')
        replacement.widgetTree.children![0]!.gestureTargetId = 'replacement-widget';
      if (change === 'removal') replacement.widgetTree.children!.splice(0, 1);
      f.renderInstrument(replacement);
      // Deliver both a pending frame and a later input before the terminal.
      frame();
      f.mouse(window, 'mousemove', 80, 80);
      frame();
      if (terminal === 'release') f.mouse(window, 'mouseup', 80, 80);
      else if (terminal === 'escape')
        act(() =>
          window.dispatchEvent(
            new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }),
          ),
        );
      else if (terminal === 'blur') act(() => window.dispatchEvent(new Event('blur')));
      else {
        unmountEditor();
      }
      await f.flush();
      expect(f.submissions).toHaveLength(before);
      expect(f.session.read().data!.saveToString()).not.toContain('gestureTargetId');
      expect(frames.size).toBe(0);
    },
  );

  it('restores nested cut/paste/move/multi-panel move/delete with one undo per action', async () => {
    const f = fixture();
    const states = [f.state()];
    f.enter('panel-a');
    f.select('knob');
    f.key('x', true);
    await f.flush();
    states.push(f.state());
    f.navigateRoot();
    f.enter('panel-b');
    f.key('v', true);
    // Move immediately, using the optimistic identity before the paste commits.
    const pastedId = f.container.querySelector<HTMLElement>('[data-widget-type="BSBKnob"]')!.dataset
      .widgetId!;
    expect(pastedId).not.toBe('knob');
    f.select(pastedId);
    f.mouse(f.widget(pastedId), 'mousedown', 10, 10);
    f.mouse(window, 'mousemove', 60, 50);
    f.mouse(window, 'mouseup', 65, 55); // Release before requestAnimationFrame.
    await f.flush();
    // Undo the move first: paste remains as its own action.
    const moved = f.state();
    await f.undo();
    states.push(f.state());
    expect(f.currentBsb().getGraphicInterface().findWidgetById(pastedId)?.x).toBe(0);
    await f.redo();
    expect(f.state()).toBe(moved);
    states.push(moved);
    f.navigateRoot();
    f.select('panel-a');
    f.select('panel-b', true);
    f.mouse(f.widget('panel-a'), 'mousedown', 10, 10);
    f.mouse(window, 'mousemove', 30, 30);
    frame();
    await f.flush(); // Pause while the mouse remains down.
    vi.spyOn(Date, 'now').mockReturnValue(Date.now() + 10_000);
    f.mouse(window, 'mousemove', 50, 50);
    frame();
    await f.flush();
    f.mouse(window, 'mouseup', 60, 60);
    await f.flush();
    states.push(f.state());
    f.select('panel-b');
    f.key('Delete');
    await f.flush();
    states.push(f.state());
    expect(f.history.isDirty()).toBe(true);
    for (let index = states.length - 2; index >= 0; index--) {
      await f.undo();
      expect(f.state()).toBe(states[index]);
    }
    expect(f.history.isDirty()).toBe(false);
    for (let index = 1; index < states.length; index++) {
      await f.redo();
      expect(f.state()).toBe(states[index]);
    }
    expect(f.history.isDirty()).toBe(true);
  });

  it('keeps rapid multi-selection nudge and deletion separate and atomic', async () => {
    const f = fixture();
    const initial = f.state();
    f.select('panel-a');
    f.select('panel-b', true);
    f.key('ArrowRight');
    f.key('Delete');
    await f.flush();
    expect(f.submissions.map((entry) => entry.phase)).toEqual(['single', 'single']);
    await f.undo();
    const children = f.canonical().widgetTree.children!;
    expect(children.map((node) => node.x)).toEqual([11, 211]);
    await f.undo();
    expect(f.state()).toBe(initial);
  });

  it('settles a pending gesture before navigation and repairs navigation after undo removes a panel', async () => {
    const f = fixture();
    const panel = f.canonical().widgetTree.children![0];
    act(() =>
      useBsbClipboardStore
        .getState()
        .setClipboard({ widgets: [panel], originX: panel.x, originY: panel.y }),
    );
    f.key('v', true);
    const newPanelId = [
      ...f.container.querySelectorAll<HTMLElement>('[data-widget-type="BSBGroup"]'),
    ].at(-1)!.dataset.widgetId!;
    f.enter(newPanelId);
    const childId = f.container.querySelector<HTMLElement>('[data-widget-type="BSBKnob"]')!.dataset
      .widgetId!;
    expect(childId).not.toBe('knob');
    f.select(childId);
    f.mouse(f.widget(childId), 'mousedown', 10, 10);
    f.mouse(window, 'mousemove', 20, 20);
    await act(async () => {
      await settleHistoryEditors(document);
    });
    await f.flush();
    await f.undo(); // Move
    await f.undo(); // Paste panel, while still inside it
    expect(f.container.textContent).not.toContain('Root');
    f.key('v', true);
    await f.flush();
    const canonicalChildren = f.canonical().widgetTree.children!;
    expect(canonicalChildren).toHaveLength(3);
    expect(canonicalChildren[2].children![0].id).not.toBe(childId);
  });

  it('records the final resize and keeps a later delete separate', async () => {
    const f = fixture();
    f.enter('panel-a');
    f.select('knob');
    const before = f.state();
    const handle = f.container.querySelector('[data-resize-edge="right"]')!;
    expect(handle).not.toBeNull();
    f.mouse(handle, 'mousedown', 10, 10);
    f.mouse(window, 'mousemove', 20, 10);
    f.mouse(window, 'mouseup', 30, 10);
    f.key('Delete');
    await f.flush();
    await f.undo();
    expect(f.currentBsb().getGraphicInterface().findWidgetById('knob')).toBeDefined();
    expect(f.state()).not.toBe(before);
    await f.undo();
    expect(f.state()).toBe(before);
  });
  it('shares add/group identities with the canonical model and restores them through history', async () => {
    const f = fixture();
    const initial = f.state();
    const add = prepareBsbWidgetCreation({
      type: 'addWidget',
      widgetType: 'BSBKnob',
      x: 30,
      y: 40,
      parentGroupId: 'panel-b',
    });
    act(() => f.dispatch({ bsbInterface: add }, { phase: 'single' }));
    const addedId = f.optimistic().widgetTree.children![1].children![0].id;
    await f.flush();
    expect(f.currentBsb().getGraphicInterface().findWidgetById(addedId)?.x).toBe(30);
    const grouped = prepareBsbWidgetCreation({
      type: 'makeGroup',
      widgetIds: ['panel-a', 'panel-b'],
    });
    act(() => f.dispatch({ bsbInterface: grouped }, { phase: 'single' }));
    const optimisticGroup = f.optimistic().widgetTree.children![0];
    await f.flush();
    const canonicalGroup = f.canonical().widgetTree.children![0];
    expect(canonicalGroup.id).toBe(optimisticGroup.id);
    expect(canonicalGroup.children!.map((node) => [node.id, node.x, node.y])).toEqual(
      optimisticGroup.children!.map((node) => [node.id, node.x, node.y]),
    );
    const final = f.state();
    await f.undo();
    await f.undo();
    expect(f.state()).toBe(initial);
    await f.redo();
    await f.redo();
    expect(f.state()).toBe(final);
  });

  it('rejects stale targets and colliding identities atomically without dirtying the project', async () => {
    const f = fixture();
    const initial = f.state();
    const wrap = (patch: BsbInterfacePatch, assignmentId = '6') => ({
      orchestra: {
        type: 'updateInstrument' as const,
        assignmentId,
        patch: { bsbInterface: patch },
      },
    });
    const panel = f.canonical().widgetTree.children![0];
    const paste = prepareBsbWidgetCreation({
      type: 'pasteWidgets',
      widgetData: JSON.stringify([panel]),
    });
    const duplicate = structuredClone(panel);
    duplicate.id = 'new-panel';
    duplicate.children![0].id = duplicate.id;
    for (const patches of [
      [wrap(paste), wrap({ type: 'moveWidget', widgetId: 'missing', x: 90, y: 90 })],
      [wrap({ type: 'addWidget', widgetType: 'BSBKnob', widgetId: 'knob', x: 0, y: 0 })],
      [wrap({ type: 'addWidget', widgetType: 'BSBKnob', parentGroupId: 'missing', x: 0, y: 0 })],
      [wrap({ type: 'pasteWidgets', widgetData: JSON.stringify([duplicate]), preserveIds: true })],
      [wrap({ type: 'moveWidget', widgetId: 'knob', x: 1, y: 1 }, 'missing')],
    ]) {
      const result = await f.history.commit(
        f.context.nextCommitRequest(
          f.documentId,
          f.session.read().revision,
          'Invalid BSB edit',
          patches,
        ),
      );
      expect(result.status).toBe('invalid');
      expect(f.state()).toBe(initial);
      expect(f.history.isDirty()).toBe(false);
      expect(f.history.read().length).toBe(0);
    }
  });
  async function startPerformanceSlider(endDispatch?: Promise<void>) {
    const f = fixture(endDispatch);
    const add = prepareBsbWidgetCreation({
      type: 'addWidget',
      widgetType: 'BSBHSlider',
      x: 0,
      y: 0,
    });
    act(() => f.dispatch({ bsbInterface: add }, { phase: 'single' }));
    const sliderId = f.optimistic().widgetTree.children!.at(-1)!.id;
    act(() =>
      f.dispatch({ bsbInterface: { type: 'setEditEnabled', value: false } }, { phase: 'single' }),
    );
    await f.flush();
    const before = f.state();
    const entries = f.history.read().length;
    const slider = f.widget(sliderId).querySelector<SVGSVGElement>('svg[role="slider"]')!;
    vi.spyOn(slider, 'getBoundingClientRect').mockReturnValue({
      x: 0,
      y: 0,
      left: 0,
      top: 0,
      right: 150,
      bottom: 20,
      width: 150,
      height: 20,
      toJSON: () => ({}),
    });
    f.mouse(slider, 'mousedown', 20, 10);
    f.mouse(window, 'mousemove', 70, 10);
    await f.flush();

    return { f, before, entries };
  }

  it.each(['session', 'document', 'assignment', 'instrument', 'widget', 'removal'])(
    'does not replay a live value after %s replacement',
    async (change) => {
      const { f } = await startPerformanceSlider();
      const submissions = f.submissions.length;
      const replacement = structuredClone(f.optimistic());
      if (change === 'session')
        act(() =>
          useProjectStore.setState({ sessionId: useProjectStore.getState().sessionId + 1 }),
        );
      if (change === 'document')
        act(() => useProjectStore.setState({ documentId: 'next-project' }));
      if (change === 'assignment') replacement.assignmentId = '7';
      if (change === 'instrument') replacement.widgetTree.gestureTargetId = 'new-instrument';
      if (change === 'widget')
        replacement.widgetTree.children!.at(-1)!.gestureTargetId = 'new-slider';
      if (change === 'removal') replacement.widgetTree.children!.pop();
      if (change !== 'session' && change !== 'document') f.renderInstrument(replacement);
      const escape = new KeyboardEvent('keydown', { key: 'Escape', cancelable: true });
      window.dispatchEvent(escape);
      expect(escape.defaultPrevented).toBe(false);
      f.mouse(window, 'mousemove', 120, 10);
      f.mouse(window, 'mouseup');
      await f.flush();
      expect(f.submissions).toHaveLength(submissions);
    },
  );

  it.each(['active', 'keydown', 'mouseup', 'pointercancel', 'Escape', 'blur', 'unmount'])(
    'waits for both terminal dispatch and patch flush before a command after %s',
    async (terminal) => {
      const dispatch = Promise.withResolvers<void>();
      const { f, before } = await startPerformanceSlider(dispatch.promise);
      const gate = Promise.withResolvers<void>();
      const flush = vi
        .spyOn(projectStore, 'flushProjectDocumentPatches')
        .mockImplementation(async () => {
          await gate.promise;
          await f.queue.flush();
          return f.session.read().revision;
        });
      f.mouse(window, 'mousemove', 120, 10);
      if (terminal === 'keydown') f.key('s', true);
      else if (terminal === 'Escape') f.key('Escape');
      else if (terminal === 'unmount') {
        unmountEditor();
      } else if (terminal !== 'active') f.mouse(window, terminal);
      const command = vi.fn();
      let pending: Promise<void> | undefined;
      try {
        await act(async () => {
          pending = executeProjectCommand(command, document);
        });
        expect(command).not.toHaveBeenCalled();
        expect(flush).not.toHaveBeenCalled();
        await act(async () => dispatch.resolve());
        expect(flush).toHaveBeenCalledExactlyOnceWith({ allowDuringSettlement: true });
        expect(command).not.toHaveBeenCalled();
        gate.resolve();
        await pending;
        expect(command).toHaveBeenCalledOnce();
        expect(f.submissions.filter((m) => m.phase === 'end')).toHaveLength(1);
        if (terminal !== 'unmount') {
          await f.undo();
          expect(f.state()).toBe(before);
        }
      } finally {
        dispatch.resolve();
        gate.resolve();
        await pending;
      }
    },
  );

  it('reports a rejected drag once and stops a command joining its final flush', async () => {
    const { f } = await startPerformanceSlider();
    const flush = Promise.withResolvers<number>();
    vi.spyOn(projectStore, 'flushProjectDocumentPatches').mockReturnValue(flush.promise);
    const report = vi.spyOn(toast, 'error').mockReturnValue('test-error');
    f.mouse(window, 'mouseup');
    const command = vi.fn();
    const pending = executeProjectCommand(command, document);
    // Another local edit can also join the pending settlement synchronously.
    const slider = f.container.querySelector('[role="slider"]')!;
    act(() => {
      slider.dispatchEvent(new KeyboardEvent('keydown', { key: 'End', bubbles: true }));
    });
    flush.reject(new Error('Rejected value'));
    await expect(pending).rejects.toThrow('Rejected value');
    expect(command).not.toHaveBeenCalled();
    expect(report).toHaveBeenCalledExactlyOnceWith(
      'Failed to save project changes: Rejected value',
    );
    await f.flush();
    await executeProjectCommand(command, document);
    expect(command).toHaveBeenCalledOnce();
  });

  it.each([
    ['undo', 'active'],
    ['redo', 'released'],
  ] as const)('stops native %s when the %s drag fails to flush', async (action, state) => {
    useProjectStore.setState({ documentId: 'bsb-project' });
    const send = vi.fn();
    vi.stubGlobal('blueAPI', {
      ...window.blueAPI,
      undoProjectHistory: send,
      redoProjectHistory: send,
    });
    const { f } = await startPerformanceSlider();
    const report = vi.spyOn(toast, 'error').mockReturnValue('test-error');
    const flush = vi
      .spyOn(projectStore, 'flushProjectDocumentPatches')
      .mockRejectedValue(new Error('Rejected value'));
    if (state === 'released') f.mouse(window, 'mouseup');
    await act(async () => {
      await dispatchHistoryAction(action, document);
    });
    expect(flush).toHaveBeenCalledOnce();
    expect(send).not.toHaveBeenCalled();
    expect(report).toHaveBeenCalledExactlyOnceWith(
      'Failed to save project changes: Rejected value',
    );
    await f.flush();
  });

  it.each(['mouseup', 'pointercancel', 'Escape', 'blur'])(
    'keeps performance slider values in one gesture across queue flushes until %s',
    async (terminal) => {
      const { f, before, entries } = await startPerformanceSlider();
      vi.spyOn(Date, 'now').mockReturnValue(Date.now() + 10_000);
      f.mouse(window, 'mousemove', 120, 10);
      if (terminal === 'Escape') f.key('Escape');
      else f.mouse(window, terminal, 120, 10);
      await f.flush();
      const settled = f.state();
      f.mouse(window, 'mousemove', 10, 10);
      f.mouse(window, 'mouseup', 10, 10);
      await f.flush();
      expect(f.history.read().length).toBe(entries + 1);
      const final = f.state();
      expect(final).toBe(settled);
      expect(final).not.toBe(before);
      await f.undo();
      expect(f.state()).toBe(before);
      await f.redo();
      expect(f.state()).toBe(final);
    },
  );
  it('settles a pending move before computing a keyboard nudge', async () => {
    const f = fixture();
    f.enter('panel-a');
    f.select('knob');
    f.mouse(f.widget('knob'), 'mousedown', 10, 10);
    f.mouse(window, 'mousemove', 60, 50);
    f.key('ArrowRight');
    await f.flush();
    expect(f.currentBsb().getGraphicInterface().findWidgetById('knob')?.x).toBe(61);
    await f.undo();
    expect(f.currentBsb().getGraphicInterface().findWidgetById('knob')?.x).toBe(60);
    await f.undo();
    expect(f.currentBsb().getGraphicInterface().findWidgetById('knob')?.x).toBe(10);
  });

  it('restores all optimistic widget baselines and cancels with no canonical action when Escape is pressed before queue flush', async () => {
    const f = fixture();
    const initial = f.state();
    f.select('panel-a');
    f.select('panel-b', true);
    f.mouse(f.widget('panel-a'), 'mousedown', 10, 10);
    f.mouse(window, 'mousemove', 50, 50);
    frame();

    const optChildren = f.optimistic().widgetTree.children!;
    expect(optChildren[0].x).toBe(50);
    expect(optChildren[1].x).toBe(250);

    act(() => {
      window.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }),
      );
    });

    const restoredOpt = f.optimistic().widgetTree.children!;
    expect(restoredOpt[0].x).toBe(10);
    expect(restoredOpt[1].x).toBe(210);

    await f.flush();
    expect(f.state()).toBe(initial);
    expect(f.history.isDirty()).toBe(false);
    expect(f.history.read().length).toBe(0);
  });

  it('restores all optimistic widget baselines and rolls back grouped records in canonical history when Escape is pressed after queue flush', async () => {
    const f = fixture();
    const initial = f.state();
    f.select('panel-a');
    f.select('panel-b', true);
    f.mouse(f.widget('panel-a'), 'mousedown', 10, 10);
    f.mouse(window, 'mousemove', 50, 50);
    frame();
    await f.flush();

    expect(f.currentBsb().getGraphicInterface().findWidgetById('panel-a')?.x).toBe(50);
    expect(f.currentBsb().getGraphicInterface().findWidgetById('panel-b')?.x).toBe(250);
    expect(f.history.isDirty()).toBe(true);

    act(() => {
      window.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }),
      );
    });

    const restoredOpt = f.optimistic().widgetTree.children!;
    expect(restoredOpt[0].x).toBe(10);
    expect(restoredOpt[1].x).toBe(210);

    await f.flush();
    expect(f.state()).toBe(initial);
    expect(f.history.isDirty()).toBe(false);
    expect(f.history.read().length).toBe(0);
  });

  it('settles active widget drag on host blur as one completed action', async () => {
    const f = fixture();
    const initial = f.state();
    f.select('panel-a');
    f.mouse(f.widget('panel-a'), 'mousedown', 10, 10);
    f.mouse(window, 'mousemove', 60, 50);
    frame();

    act(() => {
      window.dispatchEvent(new FocusEvent('blur'));
    });
    await f.flush();

    expect(f.currentBsb().getGraphicInterface().findWidgetById('panel-a')?.x).toBe(60);
    expect(f.history.isDirty()).toBe(true);
    expect(f.history.read().length).toBe(1);

    await f.undo();
    expect(f.state()).toBe(initial);
    expect(f.history.isDirty()).toBe(false);
  });

  it('restores widget size baseline when resize is cancelled via Escape', async () => {
    const f = fixture();
    f.enter('panel-a');
    f.select('knob');
    const initial = f.state();
    const handle = f.container.querySelector('[data-resize-edge="right"]')!;
    expect(handle).not.toBeNull();
    f.mouse(handle, 'mousedown', 10, 10);
    f.mouse(window, 'mousemove', 40, 10);
    frame();
    await f.flush();

    expect(f.state()).not.toBe(initial);

    act(() => {
      window.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }),
      );
    });
    await f.flush();

    expect(f.state()).toBe(initial);
    expect(f.history.isDirty()).toBe(false);
  });

  it('attaches host listeners only during active drag and removes them on settlement', async () => {
    const f = fixture();
    const addEventListenerSpy = vi.spyOn(window, 'addEventListener');
    const removeEventListenerSpy = vi.spyOn(window, 'removeEventListener');

    const moveListenersBefore = addEventListenerSpy.mock.calls.filter(
      ([type]) => type === 'mousemove',
    );
    const callCountBefore = moveListenersBefore.length;

    f.select('panel-a');
    f.mouse(f.widget('panel-a'), 'mousedown', 10, 10);

    const moveListenersDuring = addEventListenerSpy.mock.calls.filter(
      ([type]) => type === 'mousemove',
    );
    expect(moveListenersDuring.length).toBeGreaterThan(callCountBefore);

    f.mouse(window, 'mousemove', 20, 20);
    f.mouse(window, 'mouseup', 20, 20);

    const removeMoveListeners = removeEventListenerSpy.mock.calls.filter(
      ([type]) => type === 'mousemove',
    );
    expect(removeMoveListeners.length).toBeGreaterThan(0);
  });
});
