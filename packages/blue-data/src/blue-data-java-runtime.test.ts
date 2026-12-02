import { describe, expect, it } from 'vite-plus/test';
import { BlueData } from './blue-data';
import { LiveObject } from './live/live-object';
import { PythonInstrument } from './instruments/python-instrument';
import { PythonProcessor } from './note-processors/python-processor';
import { ObjectBuilder } from './sound-objects/object-builder';
import { Machine } from './sound-objects/machine';
import { Instance } from './sound-objects/instance';
import { PolyObject } from './sound-objects/poly-object';
import { PythonObject } from './sound-objects/python-object';
import { ClojureObject } from './sound-objects/clojure-object';
import { GenericScore } from './sound-objects/generic-score';
import { TrackLayerGroup } from './score/track/track-layer-group';
import { PatternsLayerGroup } from './score/patterns/patterns-layer-group';
import { PatternLayer } from './score/patterns/pattern-layer';

function createTrackProject(): {
  data: BlueData;
  track: ReturnType<TrackLayerGroup['newLayerAt']>;
} {
  const data = new BlueData();
  data.getScore().length = 0;
  const group = new TrackLayerGroup();
  const track = group.newLayerAt(0);
  data.getScore().push(group);
  return { data, track };
}

describe('BlueData Java runtime usage', () => {
  it('treats PythonObject score content as requiring the Java runtime', () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    root[0].push(new PythonObject());

    expect(data.usesJavaRuntime()).toBe(true);
  });

  it('treats Python ObjectBuilder score content as requiring the Java runtime', () => {
    const data = new BlueData();
    const root = data.getScore()[0] as PolyObject;
    const objectBuilder = new ObjectBuilder();
    objectBuilder.setLanguageType('PYTHON');
    root[0].push(objectBuilder);

    expect(data.usesJavaRuntime()).toBe(true);
  });

  it('treats PythonInstrument arrangement content as requiring the Java runtime', () => {
    const data = new BlueData();
    data.getArrangement().addInstrument(new PythonInstrument(), '1');

    expect(data.usesJavaRuntime()).toBe(true);
  });

  it('detects Java runtime dependencies owned by a Track', () => {
    const instrumentProject = createTrackProject();
    instrumentProject.track.setInstrument(new PythonInstrument());
    expect(instrumentProject.data.usesJavaRuntime()).toBe(true);

    const objectProject = createTrackProject();
    objectProject.track.push(new PythonObject());
    expect(objectProject.data.usesJavaRuntime()).toBe(true);

    const processorProject = createTrackProject();
    processorProject.track.getNoteProcessorChain().addProcessor(new PythonProcessor());
    expect(processorProject.data.usesJavaRuntime()).toBe(true);
  });

  it('treats PythonProcessor note-processor chains as requiring the Java runtime', () => {
    const data = new BlueData();
    const processor = new PythonProcessor();
    processor.setCode('pass');
    data.getScore().getNoteProcessorChain().addProcessor(processor);

    expect(data.usesJavaRuntime()).toBe(true);
  });

  it('treats a Python Live Space object as requiring the Java runtime', () => {
    const data = new BlueData();
    const liveObject = new LiveObject();
    liveObject.setSoundObject(new PythonObject());
    data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, liveObject);

    expect(data.usesJavaRuntime()).toBe(true);
  });

  it('treats a Clojure Live Space object as requiring the Java runtime', () => {
    const data = new BlueData();
    const liveObject = new LiveObject();
    liveObject.setSoundObject(new ClojureObject());
    data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, liveObject);

    expect(data.usesJavaRuntime()).toBe(true);
  });

  it('does not require the Java runtime for native-only Live Space objects', () => {
    const data = new BlueData();
    const liveObject = new LiveObject();
    liveObject.setSoundObject(new GenericScore());
    data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, liveObject);

    expect(data.usesJavaRuntime()).toBe(false);
  });

  it.each(['score', 'track', 'pattern', 'library', 'instance', 'live'] as const)(
    'detects an active converted Machine script from %s',
    (location) => {
      const data = new BlueData();
      const machine = new Machine();
      machine.setOutputMode('SCORE');
      machine.setLanguageType('PYTHON');
      if (location === 'score') (data.getScore()[0] as PolyObject)[0].push(machine);
      if (location === 'track') {
        data.getScore().length = 0;
        const group = new TrackLayerGroup();
        group.newLayerAt(0).push(machine);
        data.getScore().push(group);
      }
      if (location === 'pattern') {
        const layer = new PatternLayer();
        layer.setSoundObject(machine);
        const group = new PatternsLayerGroup();
        group.push(layer);
        data.getScore().push(group);
      }
      if (location === 'library') data.getSoundObjectLibrary().addObject(machine);
      if (location === 'instance') {
        const instance = new Instance();
        instance.setSoundObject(machine);
        (data.getScore()[0] as PolyObject)[0].push(instance);
      }
      if (location === 'live') {
        const live = new LiveObject();
        live.setSoundObject(machine);
        data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, live);
      }
      expect(data.usesJavaRuntime()).toBe(true);
    },
  );

  it('ignores inactive Machine scripts and local processors in Audio but detects active processors', () => {
    const data = new BlueData();
    const machine = new Machine();
    machine.setLanguageType('CLOJURE');
    machine.getNoteProcessorChain().addProcessor(new PythonProcessor());
    (data.getScore()[0] as PolyObject)[0].push(machine);
    expect(data.usesJavaRuntime()).toBe(false);
    machine.setOutputMode('SCORE');
    machine.setScoreMode('CSOUND_SCORE');
    expect(data.usesJavaRuntime()).toBe(true);
    machine.getNoteProcessorChain().clear();
    expect(data.usesJavaRuntime()).toBe(false);
    machine.setScoreMode('SCRIPT');
    expect(data.usesJavaRuntime()).toBe(true);
  });
});
