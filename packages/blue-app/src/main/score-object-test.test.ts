import { describe, expect, it, vi } from 'vite-plus/test';
import {
  BlueData,
  ClojureObject,
  GenericScore,
  initializeJavaScriptRuntime,
  JavaScriptObject,
  JavaScriptSession,
  Machine,
  ObjectBuilder,
  PolyObject,
  PythonObject,
  PythonProcessor,
  SoundLayer,
  TimeBehavior,
  TimeDuration,
  TimePosition,
} from '@blue/data';
import { testScoreObject } from './score-object-test';
import type { ScoreObjectEditorTargetSnapshot } from '../shared/project-editor';

function makeTarget(
  objectType: string,
  location: ScoreObjectEditorTargetSnapshot['location'],
): ScoreObjectEditorTargetSnapshot {
  return {
    selectionId: 'sobj-test',
    selectedObjectType: objectType,
    editorObjectType: objectType,
    ownerKind: 'timeline',
    displayContext: 'timeline',
    location,
    supportsTimeBehavior: true,
    supportsRepeatPoint: true,
    supportsNoteProcessorChain: true,
  };
}

describe('testScoreObject', () => {
  it('prepares JavaScript only when a Machine custom script is active', async () => {
    const data = new BlueData();
    const layer = (data.getScore()[0] as PolyObject)[0];
    const machine = new Machine();
    machine.setLanguageType('JAVASCRIPT');
    machine.setCode('score = "i1 0 1 440";');
    layer.push(machine);
    const target = makeTarget('Machine', {
      rootGroupIndex: 0,
      containerPath: [],
      layerIndex: 0,
      objectIndex: layer.length - 1,
    });
    const ensureJavaScriptEngine = vi.fn(initializeJavaScriptRuntime);
    expect((await testScoreObject(data, { target }, { ensureJavaScriptEngine })).ok).toBe(true);
    expect(ensureJavaScriptEngine).not.toHaveBeenCalled();

    machine.setOutputMode('SCORE');
    const score = await testScoreObject(data, { target }, { ensureJavaScriptEngine });
    expect(score.ok).toBe(true);
    expect(score.output).toContain('440');
    expect(ensureJavaScriptEngine).toHaveBeenCalledOnce();
  });

  it('reports unavailable Java for active Machine processors but ignores retained Audio processors', async () => {
    const data = new BlueData();
    const layer = (data.getScore()[0] as PolyObject)[0];
    const machine = new Machine();
    machine.getNoteProcessorChain().addProcessor(new PythonProcessor());
    layer.push(machine);
    const target = makeTarget('Machine', {
      rootGroupIndex: 0,
      containerPath: [],
      layerIndex: 0,
      objectIndex: layer.length - 1,
    });
    expect((await testScoreObject(data, { target })).ok).toBe(true);
    machine.setOutputMode('SCORE');
    machine.setScoreMode('CSOUND_SCORE');
    const result = await testScoreObject(data, { target });
    expect(result.ok).toBe(false);
    expect(result.error).toMatch(/Java runtime.*unavailable/i);
  });

  it('keeps a Machine and its template unchanged when score preview fails and is retried', async () => {
    const data = new BlueData();
    const layer = (data.getScore()[0] as PolyObject)[0];
    const machine = new Machine();
    machine.setOutputMode('SCORE');
    machine.setCode('score = "i1 0 1 440"');
    machine.setComment('retained clip comment');
    const template = machine.getBlueSynthBuilder();
    template.setInstrumentText('outs 0, 0');
    layer.push(machine);
    const before = data.saveToString();
    const request = {
      target: makeTarget('Machine', {
        rootGroupIndex: 0,
        containerPath: [],
        layerIndex: 0,
        objectIndex: layer.length - 1,
      }),
    };
    const evaluateJythonObjectBuilder = vi
      .fn()
      .mockResolvedValueOnce({
        ok: false,
        error: { code: 'SCRIPT_ERROR', message: 'preview failed', line: 3 },
      })
      .mockResolvedValueOnce({ ok: true, result: { scoreText: 'i1 0 1 440' } });
    const options = { javaRuntimeClient: { evaluateJythonObjectBuilder } as any };

    const failed = await testScoreObject(data, request, options);
    expect(failed).toMatchObject({ ok: false, output: '' });
    expect(failed.error).toContain('preview failed');
    expect(layer.at(-1)).toBe(machine);
    expect(machine.getBlueSynthBuilder()).toBe(template);
    expect(data.saveToString()).toBe(before);

    const retried = await testScoreObject(data, request, options);
    expect(retried.ok).toBe(true);
    expect(retried.output).toContain('440');
    expect(evaluateJythonObjectBuilder).toHaveBeenCalledTimes(2);
    expect(data.saveToString()).toBe(before);
    expect(machine.getBlueSynthBuilder()).toBe(template);
  });

  it('uses the canonical generateForCSD path for GenericScore', async () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const layer = root[0];
    const score = new GenericScore();
    score.setScoreText('i1 0 1 440');
    score.setStartTime(TimePosition.beats(2));
    layer.push(score);

    const result = await testScoreObject(data, {
      target: makeTarget('GenericScore', {
        rootGroupIndex: 0,
        containerPath: [],
        layerIndex: 0,
        objectIndex: layer.length - 1,
      }),
    });

    expect(result.ok).toBe(true);
    expect(result.output).toContain('i1\t2.0\t4\t440');
  });

  it('resolves nested score object targets before testing', async () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const rootLayer = root[0];
    const nested = new PolyObject();
    const nestedLayer = new SoundLayer();
    const score = new GenericScore();
    score.setScoreText('i2 0 1 880');

    nestedLayer.push(score);
    nested.push(nestedLayer);
    rootLayer.push(nested);

    const result = await testScoreObject(data, {
      target: makeTarget('GenericScore', {
        rootGroupIndex: 0,
        containerPath: [{ layerIndex: 0, objectIndex: rootLayer.length - 1 }],
        layerIndex: 0,
        objectIndex: 0,
      }),
    });

    expect(result.ok).toBe(true);
    expect(result.output).toContain('i2\t0.0\t4\t880');
  });

  it('measures a PolyObject JavaScript child using the project on-load session', async () => {
    await initializeJavaScriptRuntime();
    const session = new JavaScriptSession();
    try {
      const data = new BlueData();
      const root = data.getScore()[0] as PolyObject;
      const onLoad = new JavaScriptObject();
      onLoad.setOnLoadProcessable(true);
      onLoad.setJavaScriptCode('var sharedDuration = 6;');
      root[0]!.push(onLoad);

      const phrase = new PolyObject();
      phrase.newLayerAt(-1);
      phrase.setStartTime(TimePosition.beats(10));
      phrase.setTimeBehavior(TimeBehavior.NONE);
      const child = new JavaScriptObject();
      child.setTimeBehavior(TimeBehavior.NONE);
      child.setJavaScriptCode('score = "i1 0 " + sharedDuration + " 440";');
      phrase[0]!.push(child);
      root[0]!.push(phrase);
      data.processOnLoad(session);
      const baselineXml = data.saveToString();
      const ensureJavaScriptEngine = vi.fn(initializeJavaScriptRuntime);

      const result = await testScoreObject(
        data,
        {
          target: makeTarget('PolyObject', {
            rootGroupIndex: 0,
            containerPath: [],
            layerIndex: 0,
            objectIndex: root[0]!.length - 1,
          }),
          mode: 'objective-duration',
        },
        { javaScriptSession: session, ensureJavaScriptEngine },
      );

      expect(result.error).toBeUndefined();
      expect(result).toMatchObject({ ok: true, objectiveDurationBeats: 6 });
      expect(result.output).toContain('i1\t10.0\t6\t440');
      expect(ensureJavaScriptEngine).toHaveBeenCalledTimes(1);
      expect(data.saveToString()).toBe(baselineXml);
      expect(session.isDisposed()).toBe(false);
    } finally {
      session.dispose();
    }
  });

  it('measures a PolyObject after its child PythonProcessor changes the note duration', async () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const phrase = new PolyObject();
    phrase.newLayerAt(-1);
    phrase.setStartTime(TimePosition.beats(10));
    phrase.setSubjectiveDuration(TimeDuration.beats(4));
    phrase.setTimeBehavior(TimeBehavior.NONE);

    const child = new GenericScore();
    child.setScoreText('i1 0 2 440');
    child.setTimeBehavior(TimeBehavior.NONE);
    const processor = new PythonProcessor();
    processor.setCode('for note in noteList:\n    note.setSubjectiveDuration(6)');
    child.getNoteProcessorChain().addProcessor(processor);
    phrase[0]!.push(child);
    root[0]!.push(phrase);

    const processJythonNoteList = vi.fn(async ({ notes }) => ({
      ok: true,
      result: {
        notes: notes.map((note: any) => ({
          ...note,
          subjectiveDuration: 6,
          pfields: note.pfields.map((value: string, index: number) => (index === 2 ? '6' : value)),
        })),
      },
    }));
    const result = await testScoreObject(
      data,
      {
        target: makeTarget('PolyObject', {
          rootGroupIndex: 0,
          containerPath: [],
          layerIndex: 0,
          objectIndex: root[0]!.length - 1,
        }),
        mode: 'objective-duration',
      },
      { javaRuntimeClient: { processJythonNoteList } as any },
    );

    expect(result).toMatchObject({ ok: true, objectiveDurationBeats: 6 });
    expect(result.output).toContain('i1\t10.0\t6\t440');
    expect(processJythonNoteList).toHaveBeenCalledTimes(1);
  });

  it('delegates ClojureObject testing through the async Java runtime path', async () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const layer = root[0];
    const clojure = new ClojureObject();
    clojure.setClojureCode('(def score "i3 0 4 330")');
    layer.push(clojure);

    const evaluateClojureScoreObject = vi.fn(async () => ({
      ok: true,
      result: {
        scoreText: 'i3 0 4 330',
        namespace: 'user0',
      },
    }));

    const result = await testScoreObject(
      data,
      {
        target: makeTarget('ClojureObject', {
          rootGroupIndex: 0,
          containerPath: [],
          layerIndex: 0,
          objectIndex: layer.length - 1,
        }),
      },
      {
        javaRuntimeClient: {
          evaluateClojureScoreObject,
        } as any,
      },
    );

    expect(result.ok).toBe(true);
    expect(result.output).toContain('i3');
    expect(evaluateClojureScoreObject).toHaveBeenCalledWith({
      code: '(def score "i3 0 4 330")',
      blueDuration: 4,
    });
  });

  it('returns a friendly error when a ClojureObject is tested without a Java runtime', async () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const layer = root[0];
    const clojure = new ClojureObject();
    layer.push(clojure);

    const result = await testScoreObject(data, {
      target: makeTarget('ClojureObject', {
        rootGroupIndex: 0,
        containerPath: [],
        layerIndex: 0,
        objectIndex: layer.length - 1,
      }),
    });

    expect(result.ok).toBe(false);
    expect(result.error).toBe(
      'Java runtime is unavailable. Install Java 17 or newer to test Clojure objects.',
    );
  });

  it('delegates PythonObject testing through the async Java runtime path', async () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const layer = root[0];
    const pythonObject = new PythonObject();
    pythonObject.setPythonCode('score = "i4 0 4 220"');
    layer.push(pythonObject);

    const evaluateJythonScoreObject = vi.fn(async () => ({
      ok: true,
      result: {
        scoreText: 'i4 0 4 220',
      },
    }));

    const result = await testScoreObject(
      data,
      {
        target: makeTarget('PythonObject', {
          rootGroupIndex: 0,
          containerPath: [],
          layerIndex: 0,
          objectIndex: layer.length - 1,
        }),
      },
      {
        javaRuntimeClient: {
          evaluateJythonScoreObject,
        } as any,
      },
    );

    expect(result.ok).toBe(true);
    expect(result.output).toContain('i4');
    expect(evaluateJythonScoreObject).toHaveBeenCalledWith({
      code: 'score = "i4 0 4 220"',
      blueDuration: 4,
    });
  });

  it('returns a friendly error when a PythonObject is tested without a Java runtime', async () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const layer = root[0];
    const pythonObject = new PythonObject();
    layer.push(pythonObject);

    const result = await testScoreObject(data, {
      target: makeTarget('PythonObject', {
        rootGroupIndex: 0,
        containerPath: [],
        layerIndex: 0,
        objectIndex: layer.length - 1,
      }),
    });

    expect(result.ok).toBe(false);
    expect(result.error).toBe(
      'Java runtime is unavailable. Install Java 17 or newer to test Python objects.',
    );
  });

  it('delegates Python ObjectBuilder testing through the async Java runtime path', async () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const layer = root[0];
    const objectBuilder = new ObjectBuilder();
    objectBuilder.setCode('score = "i5 0 4 110"');
    layer.push(objectBuilder);

    const evaluateJythonObjectBuilder = vi.fn(async () => ({
      ok: true,
      result: {
        scoreText: 'i5 0 4 110',
      },
    }));

    const result = await testScoreObject(
      data,
      {
        target: makeTarget('ObjectBuilder', {
          rootGroupIndex: 0,
          containerPath: [],
          layerIndex: 0,
          objectIndex: layer.length - 1,
        }),
      },
      {
        javaRuntimeClient: {
          evaluateJythonObjectBuilder,
        } as any,
      },
    );

    expect(result.ok).toBe(true);
    expect(result.output).toContain('i5');
    expect(evaluateJythonObjectBuilder).toHaveBeenCalledWith({
      code: 'score = "i5 0 4 110"',
      blueDuration: 4,
      commandline: '',
    });
  });

  it('returns a friendly error when a Python ObjectBuilder is tested without a Java runtime', async () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const layer = root[0];
    const objectBuilder = new ObjectBuilder();
    layer.push(objectBuilder);

    const result = await testScoreObject(data, {
      target: makeTarget('ObjectBuilder', {
        rootGroupIndex: 0,
        containerPath: [],
        layerIndex: 0,
        objectIndex: layer.length - 1,
      }),
    });

    expect(result.ok).toBe(false);
    expect(result.error).toBe(
      'Java runtime is unavailable. Install Java 17 or newer to test Python ObjectBuilder objects.',
    );
  });

  it('delegates Clojure ObjectBuilder testing with the commandline binding', async () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const layer = root[0];
    const objectBuilder = new ObjectBuilder();
    objectBuilder.setLanguageType('CLOJURE');
    objectBuilder.setCode('(def score commandline)');
    objectBuilder.setCommandLine('i6 0 1 660');
    layer.push(objectBuilder);

    const evaluateClojureScoreObject = vi.fn(async () => ({
      ok: true,
      result: { scoreText: 'i6 0 1 660', namespace: 'user0' },
    }));

    const result = await testScoreObject(
      data,
      {
        target: makeTarget('ObjectBuilder', {
          rootGroupIndex: 0,
          containerPath: [],
          layerIndex: 0,
          objectIndex: layer.length - 1,
        }),
      },
      {
        javaRuntimeClient: { evaluateClojureScoreObject } as any,
      },
    );

    expect(result.ok).toBe(true);
    expect(evaluateClojureScoreObject).toHaveBeenCalledWith({
      code: '(def score commandline)',
      blueDuration: 4,
      commandline: 'i6 0 1 660',
    });
  });

  it('initializes JavaScript before testing a JavaScript ObjectBuilder', async () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const layer = root[0];
    const objectBuilder = new ObjectBuilder();
    objectBuilder.setLanguageType('JAVASCRIPT');
    objectBuilder.setCode('score = "i7 0 1 770";');
    layer.push(objectBuilder);
    const ensureJavaScriptEngine = vi.fn(initializeJavaScriptRuntime);

    const result = await testScoreObject(
      data,
      {
        target: makeTarget('ObjectBuilder', {
          rootGroupIndex: 0,
          containerPath: [],
          layerIndex: 0,
          objectIndex: layer.length - 1,
        }),
      },
      { ensureJavaScriptEngine },
    );

    expect(result.ok).toBe(true);
    expect(result.output).toContain('i7');
    expect(ensureJavaScriptEngine).toHaveBeenCalledTimes(1);
  });

  it('applies PythonProcessor attached to a GenericScore when Java runtime is available', async () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const layer = root[0];
    const score = new GenericScore();
    score.setScoreText('i1 0 1 440');
    const processor = new PythonProcessor();
    processor.setCode("for note in noteList:\n    note.setPField('880', 4)");
    score.getNoteProcessorChain().addProcessor(processor);
    layer.push(score);

    const processJythonNoteList = vi.fn(async ({ notes }) => ({
      ok: true,
      result: {
        notes: notes.map((note: any) => ({
          ...note,
          pfields: note.pfields.map((val: string, idx: number) => (idx === 3 ? '880' : val)),
        })),
      },
    }));

    const result = await testScoreObject(
      data,
      {
        target: makeTarget('GenericScore', {
          rootGroupIndex: 0,
          containerPath: [],
          layerIndex: 0,
          objectIndex: layer.length - 1,
        }),
      },
      {
        javaRuntimeClient: { processJythonNoteList } as any,
      },
    );

    expect(result.ok).toBe(true);
    expect(result.output).toContain('880');
    expect(result.output).not.toContain('\t440');
    expect(processJythonNoteList).toHaveBeenCalledTimes(1);
  });
});
