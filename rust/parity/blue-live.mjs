import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { referenceRequire } from './reference-build.mjs';

const { CompileData, TimeBehavior } = referenceRequire('index.js');
const { resolveTriggerTargets, scaleNotesByTempo } = referenceRequire('live/blue-live-trigger.js');
const { prepareLiveNote } = referenceRequire('live/prepare-live-note.js');

export function blueLiveCases({ add }) {
  const fixed = readFileSync(
    new URL('../fixtures/scheduled-piano-roll.blue', import.meta.url),
    'utf8',
  );
  const cell = (id, enabled, start, score) =>
    `<liveObject uniqueId="${id}"><enabled>${enabled}</enabled><soundObject type="blue.soundObject.GenericScore"><name>${id}</name><startTime type="BEATS"><csoundBeats>${start}</csoundBeats></startTime><subjectiveDuration type="BEATS"><csoundBeats>1</csoundBeats></subjectiveDuration><timeBehavior>0</timeBehavior><score>${score}</score></soundObject></liveObject>`;
  const grid =
    '<liveObjectBins columns="2" rows="2"><bin>' +
    cell('first', false, 2, 'i1.06 1 2 220 0.12\ni1.06 + . . .') +
    cell('second', true, 0, 'i1 3 -1.19 330 0.2') +
    '</bin><bin>' +
    cell('third', true, 0.25, 'i1 0.5 0.25 440 0.25') +
    '<null/></bin></liveObjectBins>';
  const live =
    '<liveData><commandLineEnabled>false</commandLineEnabled><commandLineOverride>false</commandLineOverride><tempo>120</tempo>' +
    grid +
    '</liveData>';
  add(
    'Blue Live fixed synth batch and canonical reload',
    fixed.replace('</blueData>', live + '</blueData>'),
    {
      blueLiveCase: {
        selectedId: 'first',
        edits: [
          { kind: 'setEnabled', id: 'first', enabled: true },
          { kind: 'setTempo', tempo: 30 },
          { kind: 'setScoreText', id: 'first', text: 'i1.06 2 0.2 275 0.05\n' },
        ],
      },
    },
  );
}

export function blueLiveReference(project, { selectedId, edits }) {
  const live = project.getLiveData();
  const bins = live.getLiveObjectBins();
  const compile = (mode, id) => {
    const resolved = resolveTriggerTargets(bins, mode, id);
    assert.ok(resolved.targets, JSON.stringify(resolved));
    return resolved.targets.flatMap((cell) => {
      const copy = cell.getSoundObject().deepCopy();
      copy.setTimeBehavior(TimeBehavior.NONE);
      const notes = copy.generateForCSD(
        project.getScore().getTimeContext(),
        new CompileData(),
        0,
        0,
      );
      scaleNotesByTempo(notes, 60 / live.getTempo());
      return Array.from({ length: notes.length }, (_, i) => {
        const prepared = prepareLiveNote(notes.getNote(i), cell.getUniqueId());
        assert.notEqual(typeof prepared, 'string', prepared);
        return {
          instrument: prepared.instrument,
          onsetSeconds: prepared.startSeconds,
          durationSeconds: prepared.durationSeconds,
          pfields: prepared.pfields,
        };
      });
    });
  };
  const state = () => ({ selected: compile('selected', selectedId), enabled: compile('enabled') });
  const before = state();
  for (const edit of edits) {
    switch (edit.kind) {
      case 'setEnabled':
        bins.getLiveObjectByUniqueId(edit.id).setEnabled(edit.enabled);
        break;
      case 'setTempo':
        live.setTempo(edit.tempo);
        break;
      case 'setScoreText':
        bins.getLiveObjectByUniqueId(edit.id).getSoundObject().setScoreText(edit.text);
        break;
      default:
        throw new Error('Unexpected Blue Live parity edit: ' + edit.kind);
    }
  }
  return { before, after: state(), xml: project.saveToString() };
}
