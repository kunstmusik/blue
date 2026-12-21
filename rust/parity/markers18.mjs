import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { ALL_SNAP_VALUES, beatsToTimePosition } = referenceRequire('index.js');

export function markerCases({ add, sparse, replace }) {
  const xml = replace(
    sparse,
    '<score>',
    `<markersList>
      <marker name="Later" time="8"/>
      <marker name="Cue"><time type="SECONDS"><totalSeconds>1.25</totalSeconds></time></marker>
      <marker name="Cue"><time type="BBT"><bar>1</bar><beat>1</beat><ticks>960</ticks></time></marker>
    </markersList>
    <score>
      <timeContext><tempoMap><enabled>true</enabled>
        <tempoPoint beat="0" tempo="120"/>
      </tempoMap></timeContext>
      <timeState version="2"><timeDisplay>SMPTE</timeDisplay>
        <markersRowVisible>false</markersRowVisible>
      </timeState>`,
  );
  add('marker and snap edits', xml, {
    markerEdits: [
      { type: 'move', sourceIndex: 1, beat: 3.5 },
      { type: 'move', sourceIndex: 2, beat: 1.125 },
      { type: 'setTime', sourceIndex: 2, beat: 2.5, timeBase: 'BBST' },
      { type: 'setTime', sourceIndex: 2, beat: 2.5, timeBase: 'BBST' },
      { type: 'setTime', sourceIndex: 2, beat: 1 / 6, timeBase: 'SMPTE' },
      { type: 'add', beat: 1.125 },
      { type: 'rename', sourceIndex: 2, name: 'A<&" λ' },
      { type: 'rename', sourceIndex: 2, name: 'A<&" λ' },
      { type: 'remove', sourceIndex: 1 },
      ...ALL_SNAP_VALUES.map(({ name }) => ({ type: 'setSnapValue', value: name })),
      { type: 'setSnapEnabled', enabled: true },
      { type: 'setMarkersVisible', visible: true },
    ],
  });
}

function markerState(project) {
  const score = project.getScore();
  const state = score.getTimeState();
  const context = score.getTimeContext();
  const list = project.getMarkersList();
  return {
    markers: Array.from({ length: list.size() }, (_, sourceIndex) => ({
      sourceIndex,
      name: list.getMarkerName(sourceIndex),
      beat: list.getMarkerTimePosition(sourceIndex).toBeats(context),
    })),
    snapEnabled: state.isSnapEnabled(),
    snapValue: state.getSnapValue(),
    markersVisible: state.isMarkersRowVisible(),
  };
}

// Use the same live score APIs and time conversion as the Electron marker patches.
function applyMarker(project, op) {
  const score = project.getScore();
  const state = score.getTimeState();
  const list = project.getMarkersList();
  switch (op.type) {
    case 'add':
      list.addMarkerPosition(
        op.name ?? `Marker ${list.size() + 1}`,
        beatsToTimePosition(op.beat, state.getTimeDisplay(), score.getTimeContext()),
      );
      break;
    case 'move':
      list.setMarkerTimePosition(
        op.sourceIndex,
        beatsToTimePosition(
          op.beat,
          list.getMarkerTimePosition(op.sourceIndex).getTimeBase(),
          score.getTimeContext(),
        ),
      );
      break;
    case 'setTime':
      list.setMarkerTimePosition(
        op.sourceIndex,
        beatsToTimePosition(op.beat, op.timeBase, score.getTimeContext()),
      );
      break;
    case 'rename':
      list.setMarkerName(op.sourceIndex, op.name);
      break;
    case 'remove':
      list.removeMarker(op.sourceIndex);
      break;
    case 'setSnapValue':
      state.setSnapValue(op.value);
      break;
    case 'setSnapEnabled':
      state.setSnapEnabled(op.enabled);
      break;
    case 'setMarkersVisible':
      state.setMarkersRowVisible(op.visible);
      break;
    default:
      throw new Error('Unknown marker edit ' + op.type);
  }
}

export function markerReference(project, edits, priorCsd, reload) {
  const save = () => project.saveToString();
  const before = markerState(project);
  const steps = edits.map((op) => {
    const previous = save();
    applyMarker(project, op);
    const xml = save();
    return { changed: xml !== previous, state: markerState(project), xml };
  });
  const csd = compilePair(project, save);
  assert.deepEqual(csd, { toCSD: priorCsd.toCSD, toDiskCSD: priorCsd.toDiskCSD });
  const reopened = reload(save());
  assert.equal(reopened.saveToString(), save());
  const state = markerState(reopened);
  assert.deepEqual(state, steps.at(-1).state);
  assert.deepEqual(
    compilePair(reopened, () => reopened.saveToString()),
    csd,
  );
  return { before, steps, csd, reopened: state };
}
