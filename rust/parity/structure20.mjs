import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const {
  GenericScore,
  PatternsLayerGroup,
  PolyObject,
  TrackLayerGroup,
  TimeBase,
  beatsToDuration,
  beatsToTimePosition,
  createSoundObject,
} = referenceRequire('index.js');

export function structureCases({ add, sparse, replace }) {
  const xml = replace(
    sparse,
    '</soundLayer>',
    '</soundLayer><soundLayer name="Phrases"><backgroundColor>1193046</backgroundColor></soundLayer>',
  );
  add('structure creates, duplicates and deletes a phrase', xml, {
    timeline: true,
    structureStart: 2.5,
  });
  const step = (name, op, reject = false) => ({ name, op, reject });
  add('score structure authoring across groups and nested placements', xml, {
    authoringSteps: [
      step('polyGroup', { type: 'addGroup', groupType: 'polyObject', index: 1 }),
      step('namedGroup', { type: 'renameGroup', group: 1, name: 'Composition & Study' }),
      step('secondLayer', { type: 'addLayer', group: 1, index: 1 }),
      step('container', { type: 'createPolyObject', layer: [1, 0], start: 0.25 }),
      step('nestedRoll', { type: 'createPianoRoll', layer: [1, 0, 0, 0], start: 0.5 }),
      step('nestedPattern', { type: 'createPatternObject', layer: [1, 0, 0, 0], start: 1 }),
      step('nestedPhrase', { type: 'create', layer: [1, 0, 0, 0], start: 1.75 }),
      step('pattern', { type: 'createPatternObject', layer: [1, 1], start: 0.5 }),
      step('trackGroup', { type: 'addGroup', groupType: 'track', index: 2 }),
      step('secondTrack', { type: 'addLayer', group: 2, index: 1 }),
      step('trackRoll', { type: 'createPianoRoll', layer: [2, 1], start: 1 }),
      step('invalidTrackPoly', { type: 'createPolyObject', layer: [2, 1], start: 0 }, true),
      step('movedLayer', { type: 'moveLayer', layer: [1, 1], index: 0 }),
      step('movedGroup', { type: 'moveGroup', group: 2, index: 1 }),
      step('patternsGroup', { type: 'addGroup', groupType: 'patterns', index: 3 }),
      step('patternLayer', { type: 'addLayer', group: 3, index: 0 }),
      step('removedPatternLayer', { type: 'removeLayer', layer: [3, 0] }),
      step('removedPatternsGroup', { type: 'removeGroup', group: 3 }),
      step('removedContainer', { type: 'delete', target: [2, 1, 0] }),
      step('removedLayer', { type: 'removeLayer', layer: [2, 1] }),
      step('removedGroup', { type: 'removeGroup', group: 2 }),
    ],
  });
  const owner = [0, 1, 1];
  const rows = [
    [0, 0],
    [0, 1],
    [1, 0],
  ];
  add('layer context nested siblings and explicit empty groups', xml, {
    authoringSteps: [
      step('neighbor', { type: 'createPolyObject', layer: [0, 1], start: 0 }),
      step('owner', { type: 'createPolyObject', layer: [0, 1], start: 1 }),
      step('phrase', { type: 'create', layer: [...owner, 0], start: 0 }),
      step('above', { type: 'addLayer', group: owner, index: 0 }),
      step('below', { type: 'addLayer', group: owner, index: 2 }),
      step('pushPair', { type: 'moveLayer', layer: [...owner, 2], index: 0 }),
      step('removeOne', { type: 'removeLayer', layer: [...owner, 1] }),
      step('removeNested', {
        type: 'removeLayers',
        layers: [
          [...owner, 0],
          [...owner, 1],
        ],
        removeEmptyGroups: false,
      }),
      step('appendNested', { type: 'addLayer', group: owner, index: 0 }),
      step('second', { type: 'addGroup', groupType: 'polyObject', index: 1 }),
      step('survivor', { type: 'addGroup', groupType: 'polyObject', index: 2 }),
      step('keepGroups', { type: 'removeLayers', layers: rows, removeEmptyGroups: false }),
      step('refillFirst', { type: 'addLayer', group: 0, index: 0 }),
      step('refillSecond', { type: 'addLayer', group: 1, index: 0 }),
      step('removeGroups', {
        type: 'removeLayers',
        layers: [
          [0, 0],
          [1, 0],
        ],
        removeEmptyGroups: true,
      }),
    ],
  });
  const emptyProject = (score, arrangement) =>
    sparse
      .replace(/^  <score>[\s\S]*?^  <\/score>/m, score)
      .replace(/^  <arrangement>[\s\S]*?^  <\/arrangement>/m, arrangement);
  add(
    'score authoring with explicit empty score and arrangement',
    emptyProject('<score/>', '<arrangement/>'),
    {
      authoringSteps: [
        step('firstGroup', { type: 'addGroup', groupType: 'polyObject', index: 0 }),
        step('emptyAgain', { type: 'removeGroup', group: 0 }),
      ],
    },
  );
  add('score authoring with absent score and arrangement', emptyProject('', ''), {
    authoringSteps: [step('firstRoll', { type: 'createPianoRoll', layer: [0, 0], start: 0 })],
  });
}

function capture(project, timelineReference) {
  const score = project.getScore();
  return {
    layers: Array.from(score[0], (layer, index) => ({
      name: layer.getName(),
      path: [0, index],
    })),
    xml: project.saveToString(),
    csd: compilePair(project, () => project.saveToString()),
    timeline: timelineReference(score),
  };
}

export function structureReference(project, start, reload, timelineReference) {
  const score = project.getScore();
  const layer = score[0][1];
  const context = score.getTimeContext();
  assert.equal(layer.length, 0);

  // Equivalent to Electron's Add and paste operations on a sound layer.
  const object = new GenericScore();
  object.setStartTime(beatsToTimePosition(start, object.getStartTime().getTimeBase(), context));
  object.setBackgroundColor(layer.getBackgroundColor());
  layer.push(object);
  const created = capture(project, timelineReference);

  const copy = object.deepCopy();
  const end = start + object.getSubjectiveDuration().toBeats(context);
  copy.setStartTime(beatsToTimePosition(end, object.getStartTime().getTimeBase(), context));
  layer.push(copy);
  const duplicated = capture(project, timelineReference);

  copy.setScoreText('i1 0 2 550 0.2');
  assert.notEqual(object.getScoreText(), copy.getScoreText());
  const edited = capture(project, timelineReference);
  layer.splice(layer.indexOf(object), 1);
  const deleted = capture(project, timelineReference);
  const reopened = capture(reload(deleted.xml), timelineReference);
  assert.deepEqual(reopened, deleted);
  for (const profile of ['toCSD', 'toDiskCSD']) {
    assert.equal(
      new Set([created, duplicated, edited, deleted].map(({ csd }) => csd[profile])).size,
      4,
    );
  }
  return { created, duplicated, edited, deleted, reopened };
}

export function authoringReference(project, steps, reload, timelineReference) {
  const score = project.getScore();
  const context = score.getTimeContext();
  const snapshots = {};
  const capture = (current) => {
    const layers = [];
    const visit = (group, path) => {
      for (const [index, layer] of group.entries()) {
        const row = [...path, index];
        layers.push({ name: layer.getName(), path: row });
        for (const [slot, item] of layer.entries()) {
          if (item instanceof PolyObject) visit(item, [...row, slot]);
        }
      }
    };
    for (const [index, group] of current.getScore().entries()) {
      if (group instanceof PolyObject || group instanceof TrackLayerGroup) visit(group, [index]);
    }
    return {
      layers,
      xml: current.saveToString(),
      csd: compilePair(current, () => current.saveToString()),
      timeline: timelineReference(current.getScore()),
    };
  };
  const at = (path) => path.reduce((list, index) => list[index], score);
  const move = (list, from, to) => list.splice(to, 0, list.splice(from, 1)[0]);
  const creationNames = {
    create: 'GenericScore',
    createPianoRoll: 'PianoRoll',
    createPatternObject: 'PatternObject',
    createPolyObject: 'PolyObject',
  };
  snapshots.before = capture(project);
  for (const { name, op, reject } of steps) {
    if (reject) {
      // Electron explicitly disallows a PolyObject directly on a Track.
      const type = creationNames[op.type];
      assert.equal(at(op.layer).accepts(createSoundObject(type)), false);
    } else if (Object.hasOwn(creationNames, op.type)) {
      const type = creationNames[op.type];
      const object = createSoundObject(type);
      const layer = at(op.layer);
      object.setName(type);
      object.setStartTime(beatsToTimePosition(op.start, TimeBase.BEATS, context));
      object.setSubjectiveDuration(beatsToDuration(4, TimeBase.BEATS, context));
      object.setBackgroundColor(layer.getBackgroundColor());
      layer.push(object);
    } else {
      switch (op.type) {
        case 'addGroup': {
          const group =
            op.groupType === 'polyObject'
              ? new PolyObject(true)
              : op.groupType === 'track'
                ? new TrackLayerGroup()
                : new PatternsLayerGroup();
          const layer = group.newLayerAt(0);
          // Match controlled authored IDs for this fixture's first Track group and Track.
          if (group instanceof TrackLayerGroup) {
            group.setUniqueId('blue-track-group-0');
            layer.setUniqueId('blue-track-0');
          }
          score.splice(op.index, 0, group);
          break;
        }
        case 'renameGroup':
          score[op.group].setName(op.name);
          break;
        case 'moveGroup':
          move(score, op.group, op.index);
          break;
        case 'removeGroup':
          score.splice(op.group, 1);
          break;
        case 'addLayer': {
          const group = Array.isArray(op.group) ? at(op.group) : score[op.group];
          const layer = group.newLayerAt(op.index);
          if (group instanceof TrackLayerGroup) layer.setUniqueId('blue-track-1');
          break;
        }
        case 'moveLayer':
          move(at(op.layer.slice(0, -1)), op.layer.at(-1), op.index);
          break;
        case 'removeLayers': {
          // Resolve every row before deleting siblings so indices cannot drift.
          const targets = op.layers.map((path) => [at(path.slice(0, -1)), at(path)]);
          for (const [group, row] of targets) {
            const index = group.indexOf(row);
            assert.ok(index >= 0);
            group.removeLayers(index, index);
            if (!group.length && op.removeEmptyGroups) {
              assert.ok(score.includes(group));
              score.splice(score.indexOf(group), 1);
            }
          }
          break;
        }
        case 'removeLayer':
          at(op.layer.slice(0, -1)).removeLayers(op.layer.at(-1), op.layer.at(-1));
          break;
        case 'delete':
          at(op.target.slice(0, -1)).splice(op.target.at(-1), 1);
          break;
        default:
          assert.fail('Unrecognized authoring edit ' + op.type);
      }
    }
    snapshots[name] = capture(project);
  }
  const final = snapshots[steps.at(-1).name];
  snapshots.reopened = capture(reload(final.xml));
  assert.deepEqual(snapshots.reopened, final);
  return snapshots;
}
