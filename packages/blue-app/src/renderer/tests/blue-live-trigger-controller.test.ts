import fs from 'node:fs';
import * as external from '../../main/external-executor';
import os from 'node:os';
import path from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { BlueData, GenericScore, LiveObject, LiveObjectBins, PythonObject } from '@blue/data';
import { createModernProject, createRuntimeBackedLiveData } from '@blue/data';
import {
  BlueLiveTriggerController,
  type BlueLiveTriggerControllerAccessors,
} from '../../main/blue-live-trigger-controller';
import {
  createClipWithLibraryScale,
  referencedTuningProcessor,
} from '../../main/tuning-scale-test-support';
import {
  createDeferredPreparation as createDeferred,
  createBlueLiveTriggerHarness,
  type BlueLiveTriggerHarness,
} from './helpers/blue-live-trigger-harness';

function buildAccessors(harness: BlueLiveTriggerHarness): BlueLiveTriggerControllerAccessors {
  return {
    getCanonicalProject: () => harness.canonicalProject.data,
    getProjectSessionId: () => harness.canonicalProject.sessionId,
    getDocumentRevision: () => harness.canonicalProject.revision,
    getBlueLiveSession: () => harness.engine,
    getJavaScriptSession: () => null,
    getJavaRuntimeSessionManager: () => ({
      ensureReady: async () => harness.javaRuntime,
    }),
    getCurrentFilePath: () => null,
  };
}

async function waitForJythonScoreCall(
  harness: BlueLiveTriggerHarness,
  expectedCalls: number,
): Promise<void> {
  for (let attempt = 0; attempt < 200; attempt++) {
    if (harness.javaRuntime.calls.jythonScore === expectedCalls) {
      return;
    }
    await Promise.resolve();
  }
  expect(harness.javaRuntime.calls.jythonScore).toBe(expectedCalls);
}

describe('BlueLiveTriggerController (US1 selected/enabled submission)', () => {
  let harness: BlueLiveTriggerHarness;
  let controller: BlueLiveTriggerController;

  afterEach(() => {
    harness?.reset();
  });

  function setup(data: BlueData): void {
    harness = createBlueLiveTriggerHarness(data);
    harness.engine.start();
    controller = new BlueLiveTriggerController(buildAccessors(harness));
  }

  it('rejects when no project is loaded', async () => {
    harness = createBlueLiveTriggerHarness(null);
    harness.engine.start();
    controller = new BlueLiveTriggerController(buildAccessors(harness));
    const result = await controller.trigger({ mode: 'enabled' });
    expect(result.status).toBe('rejected');
    expect(result.code).toBe('no-project');
  });

  it('rejects when Blue Live is not running', async () => {
    setup(createModernProject());
    harness.engine.stop();
    const result = await controller.trigger({ mode: 'enabled' });
    expect(result.status).toBe('rejected');
    expect(result.code).toBe('not-running');
  });

  it('rejects an invalid request', async () => {
    setup(createModernProject());
    const result = await controller.trigger({ mode: 'selected', liveObjectId: '  ' });
    expect(result.status).toBe('rejected');
    expect(result.code).toBe('invalid-request');
  });

  it('submits an enabled batch and reports counts', async () => {
    setup(createModernProject());
    const result = await controller.trigger({ mode: 'enabled' });
    expect(result.status).toBe('submitted');
    expect(result.ok).toBe(true);
    expect(result.targetCount).toBe(3);
    expect(result.noteCount).toBe(3);
    expect(harness.engine.submissions).toHaveLength(1);
  });

  it('submits a selected disabled cell regardless of enabled flag', async () => {
    setup(createModernProject());
    const result = await controller.trigger({ mode: 'selected', liveObjectId: 'lo-00' });
    expect(result.status).toBe('submitted');
    expect(result.targetCount).toBe(1);
  });

  it('resolves only the selected Live target and rejects a failed batch before submission', async () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-live-scale-'));
    const valid = path.join(directory, 'live.scl');
    const missing = path.join(directory, 'unavailable-live.scl');
    fs.writeFileSync(valid, 'One degree\n1\n2\n', 'utf8');
    const { data, item } = createClipWithLibraryScale(valid);
    const bins = new LiveObjectBins(2, 1);
    const selected = new LiveObject();
    selected.setSoundObject(item.deepCopy('history'));
    selected.setEnabled(true);
    bins.setLiveObject(0, 0, selected);
    const unavailable = new LiveObject();
    const score = new GenericScore();
    score.setScoreText('i1 0 1 8.0');
    score.getNoteProcessorChain().addProcessor(referencedTuningProcessor(missing));
    unavailable.setSoundObject(score);
    unavailable.setEnabled(true);
    bins.setLiveObject(1, 0, unavailable);
    data.getLiveData().setLiveObjectBins(bins);
    const before = data.saveToString();
    setup(data);
    const readFile = vi.spyOn(fs, 'readFileSync');
    try {
      const result = await controller.trigger({
        mode: 'selected',
        liveObjectId: selected.getUniqueId(),
      });
      expect(result.status).toBe('submitted');
      expect(harness.engine.submissions[0]?.scoreText.trim()).toMatch(/\b440(?:\.0)?$/);
      expect(readFile).toHaveBeenCalledWith(valid, 'utf8');
      expect(readFile).not.toHaveBeenCalledWith(missing, 'utf8');

      const batch = await controller.trigger({ mode: 'enabled' });
      expect(batch).toMatchObject({
        status: 'failed',
        code: 'generation-failed',
        message: expect.stringContaining('Unresolved tuning scale ' + missing),
      });
      expect(readFile).toHaveBeenCalledWith(missing, 'utf8');
      expect(harness.engine.submissions).toHaveLength(1);
      expect(data.saveToString()).toBe(before);
    } finally {
      readFile.mockRestore();
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });

  it('returns target-not-found for a missing selected id', async () => {
    setup(createModernProject());
    const result = await controller.trigger({ mode: 'selected', liveObjectId: 'missing' });
    expect(result.status).toBe('rejected');
    expect(result.code).toBe('target-not-found');
  });

  it('returns empty when no cells are enabled', async () => {
    const data = new BlueData();
    setup(data);
    const result = await controller.trigger({ mode: 'enabled' });
    expect(result.status).toBe('empty');
    expect(result.ok).toBe(true);
    expect(harness.engine.submissions).toHaveLength(0);
  });

  it('returns empty without an engine call when targets generate zero notes', async () => {
    const data = new BlueData();
    const bins = new LiveObjectBins(1, 1);
    const target = new LiveObject();
    const score = new GenericScore();
    score.setScoreText('');
    target.setUniqueId('empty-score');
    target.setEnabled(true);
    target.setSoundObject(score);
    bins.setLiveObject(0, 0, target);
    data.getLiveData().setLiveObjectBins(bins);
    setup(data);

    const result = await controller.trigger({ mode: 'enabled' });

    expect(result.status).toBe('empty');
    expect(result.targetCount).toBe(1);
    expect(result.noteCount).toBe(0);
    expect(harness.engine.submissions).toHaveLength(0);
  });

  it('cancels the external Machine executor immediately when closing the trigger gate', async () => {
    setup(createRuntimeBackedLiveData().data);
    const capture = vi.spyOn(external, 'createExternalMachineExecutor');
    const deferred = createDeferred();
    harness.javaRuntime.setOptions({ waitFor: deferred.promise });
    try {
      const first = controller.trigger({ mode: 'selected', liveObjectId: 'rt-py' });
      await waitForJythonScoreCall(harness, 1);
      const signal = capture.mock.calls[0]?.[1];
      expect(signal?.aborted).toBe(false);
      controller.closeGate();
      expect(signal?.aborted).toBe(true);
      deferred.resolve();
      expect((await first).status).toBe('stale');
    } finally {
      deferred.resolve();
      capture.mockRestore();
    }
  });

  it('returns busy when a job is already in flight', async () => {
    const fixture = createRuntimeBackedLiveData();
    setup(fixture.data);
    const deferred = createDeferred();
    harness.javaRuntime.setOptions({ waitFor: deferred.promise });
    const first = controller.trigger({ mode: 'selected', liveObjectId: 'rt-py' });
    await waitForJythonScoreCall(harness, 1);
    const second = await controller.trigger({ mode: 'enabled' });
    expect(second.status).toBe('busy');
    deferred.resolve();
    await first;
  });

  it('lets a new audio session prepare while an obsolete Java trigger is still running', async () => {
    setup(createRuntimeBackedLiveData().data);
    const old = createDeferred();
    const next = createDeferred();
    const selected = { mode: 'selected', liveObjectId: 'rt-py' } as const;
    harness.javaRuntime.setOptions({ waitFor: old.promise });
    const first = controller.trigger(selected);
    await waitForJythonScoreCall(harness, 1);
    harness.engine.recompile();
    harness.javaRuntime.setOptions({ waitFor: next.promise, scoreText: 'i7 3 2 0.5' });
    const second = controller.trigger(selected);
    try {
      await waitForJythonScoreCall(harness, 2);
      old.resolve();
      expect((await first).status).toBe('stale');
      expect(controller.isBusy()).toBe(true);
      expect((await controller.trigger(selected)).status).toBe('busy');
    } finally {
      old.resolve();
      next.resolve();
      await Promise.all([first, second]);
    }
    expect((await second).status).toBe('submitted');
    expect(harness.engine.submissions).toHaveLength(1);
    expect(controller.isBusy()).toBe(false);
  });

  it('acquires the Java runtime and submits its exact generated score', async () => {
    const fixture = createRuntimeBackedLiveData();
    setup(fixture.data);
    harness.javaRuntime.setOptions({ scoreText: 'i7 3 2 0.5' });

    const result = await controller.trigger({ mode: 'selected', liveObjectId: 'rt-py' });

    expect(result.status).toBe('submitted');
    expect(harness.javaRuntime.calls.jythonScore).toBe(1);
    expect(harness.engine.submissions).toHaveLength(1);
    expect(harness.engine.submissions[0]?.scoreText.trim()).toBe('i7\t3.0\t2\t0.5');
  });

  it('returns engine-rejected when submission fails', async () => {
    setup(createModernProject());
    harness.engine.submitOk = false;
    const result = await controller.trigger({ mode: 'enabled' });
    expect(result.status).toBe('failed');
    expect(result.code).toBe('engine-rejected');
  });

  it('does not mutate the canonical project during a trigger', async () => {
    const data = createModernProject();
    const before = data.saveToString();
    setup(data);
    await controller.trigger({ mode: 'enabled' });
    expect(data.saveToString()).toBe(before);
  });
});

describe('BlueLiveTriggerController (US2 stale fence)', () => {
  let harness: BlueLiveTriggerHarness;
  let controller: BlueLiveTriggerController;

  afterEach(() => {
    harness?.reset();
  });

  function setup(data: BlueData): void {
    harness = createBlueLiveTriggerHarness(data);
    harness.engine.start();
    controller = new BlueLiveTriggerController(buildAccessors(harness));
  }

  it('does not evaluate a selected Java source whose runtime finishes acquiring after cancellation', async () => {
    setup(createRuntimeBackedLiveData().data);
    const started = createDeferred();
    const ready = createDeferred();
    const ensureReady = vi.fn(async () => {
      started.resolve();
      await ready.promise;
      return harness.javaRuntime;
    });
    controller = new BlueLiveTriggerController({
      ...buildAccessors(harness),
      getJavaRuntimeSessionManager: () => ({ ensureReady }),
    });
    const trigger = controller.trigger({ mode: 'selected', liveObjectId: 'rt-py' });
    await started.promise;
    harness.canonicalProject.advanceRevision();
    ready.resolve();
    await expect(trigger).resolves.toMatchObject({ status: 'stale', code: 'stale-document' });
    expect(ensureReady).toHaveBeenCalledOnce();
    expect(harness.javaRuntime.calls.jythonScore).toBe(0);
    expect(harness.engine.submissions).toHaveLength(0);
  });

  it('returns stale-session when the Blue Live session generation changes during preparation', async () => {
    const fixture = createRuntimeBackedLiveData();
    setup(fixture.data);
    const deferred = createDeferred();
    harness.javaRuntime.setOptions({ waitFor: deferred.promise });
    const triggerPromise = controller.trigger({ mode: 'selected', liveObjectId: 'rt-py' });
    await waitForJythonScoreCall(harness, 1);
    harness.engine.recompile();
    deferred.resolve();
    const result = await triggerPromise;
    expect(result.status).toBe('stale');
    expect(result.code).toBe('stale-session');
    expect(harness.engine.submissions).toHaveLength(0);
  });

  it('returns stale-document when the document revision changes during preparation', async () => {
    const fixture = createRuntimeBackedLiveData();
    setup(fixture.data);
    const deferred = createDeferred();
    harness.javaRuntime.setOptions({ waitFor: deferred.promise });
    const triggerPromise = controller.trigger({ mode: 'selected', liveObjectId: 'rt-py' });
    await waitForJythonScoreCall(harness, 1);
    harness.canonicalProject.advanceRevision();
    deferred.resolve();
    const result = await triggerPromise;
    expect(result.status).toBe('stale');
    expect(result.code).toBe('stale-document');
    expect(harness.engine.submissions).toHaveLength(0);
  });

  it('returns stale-document when the project is replaced during preparation', async () => {
    const fixture = createRuntimeBackedLiveData();
    setup(fixture.data);
    const deferred = createDeferred();
    harness.javaRuntime.setOptions({ waitFor: deferred.promise });
    const triggerPromise = controller.trigger({ mode: 'selected', liveObjectId: 'rt-py' });
    await waitForJythonScoreCall(harness, 1);
    harness.canonicalProject.replaceData(new BlueData());
    deferred.resolve();
    const result = await triggerPromise;
    expect(result.status).toBe('stale');
    expect(result.code).toBe('stale-document');
    expect(harness.engine.submissions).toHaveLength(0);
  });
});

describe('BlueLiveTriggerController stress (SC-003/SC-004)', () => {
  it('100 revision changes during preparation submit zero stale events', async () => {
    const fixture = createRuntimeBackedLiveData();
    const harness = createBlueLiveTriggerHarness(fixture.data);
    harness.engine.start();
    const controller = new BlueLiveTriggerController(buildAccessors(harness));

    for (let i = 0; i < 100; i++) {
      const deferred = createDeferred();
      harness.javaRuntime.setOptions({ waitFor: deferred.promise });
      const triggerPromise = controller.trigger({ mode: 'selected', liveObjectId: 'rt-py' });
      await waitForJythonScoreCall(harness, i + 1);
      harness.canonicalProject.advanceRevision();
      deferred.resolve();
      const result = await triggerPromise;
      expect(result.status).toBe('stale');
      expect(result.code).toBe('stale-document');
    }
    expect(harness.engine.submissions).toHaveLength(0);
    harness.reset();
  });

  it('100 stop/recompile/project-replacement cycles submit zero obsolete events', async () => {
    const fixture = createRuntimeBackedLiveData();
    const harness = createBlueLiveTriggerHarness(fixture.data);
    harness.engine.start();
    const controller = new BlueLiveTriggerController(buildAccessors(harness));

    for (let i = 0; i < 100; i++) {
      const deferred = createDeferred();
      harness.javaRuntime.setOptions({ waitFor: deferred.promise });
      const triggerPromise = controller.trigger({ mode: 'selected', liveObjectId: 'rt-py' });
      await waitForJythonScoreCall(harness, i + 1);
      controller.closeGate();
      harness.engine.stop();
      harness.canonicalProject.replaceData(fixture.data);
      harness.engine.start();
      controller.openGate();
      deferred.resolve();
      const result = await triggerPromise;
      expect(result.status).toBe('stale');
      expect(result.code).toBe('stale-document');
    }
    expect(harness.engine.submissions).toHaveLength(0);
    harness.reset();
  });
});

describe('BlueLiveTriggerController Repeat scheduling', () => {
  let harness: BlueLiveTriggerHarness;
  let controller: BlueLiveTriggerController;

  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    controller?.stopRepeatSchedule();
    harness?.reset();
    vi.useRealTimers();
  });

  it('refuses invalid settings and unavailable audio before writing Repeat history', async () => {
    const data = createModernProject();
    const live = data.getLiveData();
    live.setRepeatEnabled(false);
    live.setTempo(0);
    harness = createBlueLiveTriggerHarness(data);
    harness.engine.start();
    const retainInput = vi.fn(() => null);
    Object.assign(harness.engine, { retainInput });
    controller = new BlueLiveTriggerController(buildAccessors(harness));
    const commit = vi.fn(async () => true);
    expect(await controller.changeRepeat(true, commit)).toMatchObject({
      ok: false,
      message: /Tempo/,
    });
    expect(retainInput).not.toHaveBeenCalled();
    live.setTempo(120);
    expect(await controller.changeRepeat(true, commit)).toMatchObject({ ok: false });
    expect(retainInput).toHaveBeenCalledOnce();
    expect(commit).not.toHaveBeenCalled();
    expect(controller.repeatArmed).toBe(false);
  });

  it('returns the pending Repeat hold on a stale or rejected history commit', async () => {
    const data = createModernProject();
    data.getLiveData().setRepeatEnabled(false);
    harness = createBlueLiveTriggerHarness(data);
    harness.engine.start();
    const release = vi.fn();
    Object.assign(harness.engine, { retainInput: () => release, cancellationEpoch: 1n });
    controller = new BlueLiveTriggerController(buildAccessors(harness));
    const result = await controller.changeRepeat(true, async (current) => {
      expect(current()).toBe(true);
      Object.assign(harness.engine, { cancellationEpoch: 2n });
      return current();
    });
    expect(result.ok).toBe(false);
    expect(release).toHaveBeenCalledOnce();
    await expect(
      controller.changeRepeat(true, async () => {
        throw new Error('busy');
      }),
    ).rejects.toThrow('busy');
    expect(release).toHaveBeenCalledTimes(2);
    expect(controller.repeatArmed).toBe(false);
    expect(data.getLiveData().isRepeatEnabled()).toBe(false);
  });

  it('restores saved Repeat disarmed, then runs exactly 32 explicitly armed periods', async () => {
    const data = createModernProject();
    data.getLiveData().setTempo(120);
    data.getLiveData().setRepeat(2);
    data.getLiveData().setRepeatEnabled(true);
    harness = createBlueLiveTriggerHarness(data);
    harness.engine.start();
    controller = new BlueLiveTriggerController(buildAccessors(harness));

    expect(controller.syncRepeatSchedule()).toEqual({ ok: true });
    await vi.advanceTimersByTimeAsync(5000);
    expect(harness.engine.submissions).toHaveLength(0);
    expect(controller.setRepeatArmed(true)).toEqual({ ok: true });
    await vi.advanceTimersByTimeAsync(31_999);
    expect(harness.engine.submissions).toHaveLength(31);
    await vi.advanceTimersByTimeAsync(1);
    expect(harness.engine.submissions).toHaveLength(32);

    data.getLiveData().setRepeatEnabled(false);
    expect(controller.syncRepeatSchedule()).toEqual({ ok: true });
    data.getLiveData().setRepeatEnabled(true); // Redo preserves authorship without arming.
    expect(controller.syncRepeatSchedule()).toEqual({ ok: true });
    await vi.advanceTimersByTimeAsync(5000);
    expect(harness.engine.submissions).toHaveLength(32);
  });

  it('schedules the next tick from new Tempo or Repeat settings', async () => {
    const data = createModernProject();
    data.getLiveData().setTempo(120);
    data.getLiveData().setRepeat(4);
    data.getLiveData().setRepeatEnabled(true);
    harness = createBlueLiveTriggerHarness(data);
    harness.engine.start();
    controller = new BlueLiveTriggerController(buildAccessors(harness));

    controller.setRepeatArmed(true);
    await vi.advanceTimersByTimeAsync(1900);
    data.getLiveData().setRepeat(2);
    controller.syncRepeatSchedule();
    await vi.advanceTimersByTimeAsync(999);
    expect(harness.engine.submissions).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(1);
    expect(harness.engine.submissions).toHaveLength(1);

    await vi.advanceTimersByTimeAsync(300);
    data.getLiveData().setTempo(240);
    controller.syncRepeatSchedule();
    await vi.advanceTimersByTimeAsync(499);
    expect(harness.engine.submissions).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(harness.engine.submissions).toHaveLength(2);
  });

  it('skips repeat ticks that arrive while another trigger is busy', async () => {
    const data = new BlueData();
    const bins = new LiveObjectBins(1, 1);
    const pythonObject = new PythonObject();
    pythonObject.setPythonCode('score = "i1 0 1 440"');
    const liveObject = new LiveObject();
    liveObject.setUniqueId('repeat-python');
    liveObject.setEnabled(true);
    liveObject.setSoundObject(pythonObject);
    bins.setLiveObject(0, 0, liveObject);
    data.getLiveData().setLiveObjectBins(bins);
    data.getLiveData().setTempo(300);
    data.getLiveData().setRepeat(1);
    data.getLiveData().setRepeatEnabled(true);
    harness = createBlueLiveTriggerHarness(data);
    harness.engine.start();
    controller = new BlueLiveTriggerController(buildAccessors(harness));

    const deferred = createDeferred();
    harness.javaRuntime.setOptions({ waitFor: deferred.promise });
    const manualTrigger = controller.trigger({ mode: 'selected', liveObjectId: 'repeat-python' });
    await waitForJythonScoreCall(harness, 1);
    controller.setRepeatArmed(true);
    await vi.advanceTimersByTimeAsync(600);

    expect(harness.javaRuntime.calls.jythonScore).toBe(1);
    expect(harness.engine.submissions).toHaveLength(0);

    deferred.resolve();
    expect((await manualTrigger).status).toBe('submitted');
    expect(harness.engine.submissions).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(199);
    expect(harness.engine.submissions).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(harness.engine.submissions).toHaveLength(2);

    const pending = createDeferred();
    harness.javaRuntime.setOptions({ waitFor: pending.promise });
    await vi.advanceTimersByTimeAsync(200);
    await waitForJythonScoreCall(harness, 3);
    controller.setRepeatArmed(false);
    pending.resolve();
    await vi.advanceTimersByTimeAsync(1000);
    expect(harness.engine.submissions).toHaveLength(2);
  });

  it('reads the current enabled set on each deadline and retains audio until disarmed', async () => {
    const data = createModernProject();
    const live = data.getLiveData();
    live.setTempo(120);
    live.setRepeat(1);
    live.setRepeatEnabled(true);
    const cell = live.getLiveObjectBins().getLiveObject(0, 0)!;
    harness = createBlueLiveTriggerHarness(data);
    harness.engine.start();
    const release = vi.fn();
    controller = new BlueLiveTriggerController({
      ...buildAccessors(harness),
      getBlueLiveSession: () => harness.engine,
    });
    Object.assign(harness.engine, { retainInput: () => release });
    for (const enabled of live.getLiveObjectBins().getEnabledLiveObjectSet())
      enabled.setEnabled(false);
    controller.setRepeatArmed(true);
    await vi.advanceTimersByTimeAsync(500);
    expect(harness.engine.submissions).toHaveLength(0);
    expect(release).toHaveBeenCalledOnce(); // The empty trigger releases its temporary lease.
    expect(controller.repeatArmed).toBe(true);
    cell.setEnabled(true);
    await vi.advanceTimersByTimeAsync(500);
    expect(harness.engine.submissions).toHaveLength(1);
    expect(release).toHaveBeenCalledTimes(2); // Temporary trigger leases.
    controller.setRepeatArmed(false);
    expect(release).toHaveBeenCalledTimes(3);
  });

  it('skips elapsed deadlines when the event loop wakes late', async () => {
    const clock = vi.spyOn(performance, 'now').mockReturnValue(0);
    try {
      const data = createModernProject();
      data.getLiveData().setTempo(120);
      data.getLiveData().setRepeat(1);
      data.getLiveData().setRepeatEnabled(true);
      harness = createBlueLiveTriggerHarness(data);
      harness.engine.start();
      controller = new BlueLiveTriggerController(buildAccessors(harness));
      expect(controller.setRepeatArmed(true).ok).toBe(true);
      clock.mockReturnValue(2000);
      await vi.advanceTimersByTimeAsync(500);
      expect(harness.engine.submissions).toHaveLength(0);
      clock.mockReturnValue(2500);
      await vi.advanceTimersByTimeAsync(500);
      expect(harness.engine.submissions).toHaveLength(1);
    } finally {
      clock.mockRestore();
    }
  });

  it('does not schedule while the session is stopped and cancels on gate closure', async () => {
    const data = createModernProject();
    data.getLiveData().setRepeatEnabled(true);
    harness = createBlueLiveTriggerHarness(data);
    controller = new BlueLiveTriggerController(buildAccessors(harness));

    controller.syncRepeatSchedule();
    await vi.advanceTimersByTimeAsync(5000);
    expect(harness.engine.submissions).toHaveLength(0);

    harness.engine.start();
    controller.syncRepeatSchedule();
    controller.closeGate();
    await vi.advanceTimersByTimeAsync(5000);
    expect(harness.engine.submissions).toHaveLength(0);
  });
});
