import { expect, it } from 'vite-plus/test';
import { BlueData } from '../blue-data';
import { LiveObject } from '../live/live-object';
import { FrozenSoundObject } from '../sound-objects/frozen-sound-object';
import { GenericScore } from '../sound-objects/generic-score';
import { Instance } from '../sound-objects/instance';
import { PolyObject } from '../sound-objects/poly-object';
import { PatternLayer } from './patterns/pattern-layer';
import { PatternsLayerGroup } from './patterns/patterns-layer-group';
import { visitScoreGraph } from './visit-score-graph';

it('visits nested, library and Live objects once through shared and cyclic references', () => {
  const project = new BlueData();
  const nested = new GenericScore();
  const frozen = new FrozenSoundObject();
  frozen.setFrozenSoundObject(nested);
  const shared = new Instance();
  shared.setSoundObject(frozen);
  (project.getScore()[0] as PolyObject).addSoundObject(0, shared);
  const patterns = new PatternsLayerGroup();
  const layer = new PatternLayer();
  layer.setSoundObject(shared);
  patterns.push(layer);
  project.getScore().push(patterns);
  const library = new GenericScore();
  project.getSoundObjectLibrary().addObject(library);
  const live = new LiveObject();
  const cycle = new Instance();
  cycle.setSoundObject(cycle);
  live.setSoundObject(cycle);
  project.getLiveData().getLiveObjectBins().setLiveObject(0, 0, live);
  const visited: object[] = [];
  visitScoreGraph(project, (node) => visited.push(node));
  for (const node of [project.getScore(), layer, shared, frozen, nested, library, cycle]) {
    expect(visited.filter((item) => item === node)).toHaveLength(1);
  }
});
