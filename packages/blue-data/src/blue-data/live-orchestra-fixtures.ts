import { BlueData } from '../blue-data';
import { GenericInstrument } from '../instruments/generic-instrument';
import { Channel } from '../mixer/channel';
import { Effect } from '../mixer/effect';
import { Send } from '../mixer/send';
import { UDOStyle } from '../opcodes/udo-style';
import { Track } from '../score/track/track';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { PianoRoll } from '../sound-objects/piano-roll';
import { PianoNote } from '../sound-objects/piano-roll/piano-note';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { CurveType } from '../time/curve-type';
import { TimeDuration } from '../time/time-duration';

const sampleRate = 48_000;
const tempo = 120;
const quantum = 64;
const framesPerBeat = (sampleRate * 60) / tempo;

export const orchestraTestTiming = {
  sampleRate,
  quantum,
  editFrame: 128 * quantum,
  returnFrame: 224 * quantum,
  endFrame: 600 * quantum,
} as const;

export const orchestraTestBodies = {
  drums: 'aHit = p4\nblueMixerOut aHit, aHit * 0.125',
  lead:
    'aEnv linsegr 0, 0.008, 1, 0.2, 0\n' +
    'aLead oscili p5 * aEnv, p4 + p1 * 0.125 + p2 * 7 + p3 * 3\n' +
    'blueMixerOut aLead, aLead * 0.5',
  revision:
    'aEnv linsegr 0, 0.008, 1, 0.2, 0\n' +
    'aLead oscili p5 * aEnv * 0.25, p4 * 2 + p1 * 0.125 + p2 * 7 + p3 * 3\n' +
    'blueMixerOut aLead * -0.5, aLead',
} as const;

type Note = readonly [block: number, blocks: number, target: string, ...fields: number[]];

function makeSound(name: string, blocks: number, notes: readonly Note[]): PianoRoll {
  const roll = new PianoRoll();
  roll.setName(name);
  roll.setInstrumentId(notes[0]![2]);
  roll.setNoteTemplate('i <INSTR_ID> <START> <DUR> 0 0');
  roll.setTimeBehavior(TimeBehavior.NONE);
  roll.setSubjectiveDuration(TimeDuration.beats((blocks * quantum) / framesPerBeat));
  for (const [block, duration, target, ...fields] of notes) {
    const note = new PianoNote();
    note.start = (block * quantum) / framesPerBeat;
    note.duration = (duration * quantum) / framesPerBeat;
    note.initFields(roll.getFieldDefinitions());
    note.setNoteTemplate(
      `i ${target} <START> <DUR> ${fields.length === 1 ? [...fields, 0].join(' ') : fields.join(' ')}`,
    );
    roll.addNote(note);
  }
  return roll;
}

function addTrack(group: TrackLayerGroup, id: string, name: string): Track {
  const track = new Track();
  track.setUniqueId(id);
  track.setName(name);
  group.push(track);
  return track;
}

function addSourceChannel(data: BlueData, name: string, association: string): Channel {
  const channel = new Channel();
  channel.setAssociation(association);
  channel.setName(name);
  data.getMixer().getChannels().push(channel);
  return channel;
}

/** Builds fresh authored sources with exact block onsets, sustained overlaps, and stereo discriminators. */
export function makeLiveOrchestraFixture({
  sparse = false,
  mixing = true,
  statefulMixer = true,
  renamedStrip = false,
  embeddedLead = false,
  includeLead = true,
  differentFractionalTags = false,
}: {
  sparse?: boolean;
  mixing?: boolean;
  statefulMixer?: boolean;
  renamedStrip?: boolean;
  embeddedLead?: boolean;
  includeLead?: boolean;
  differentFractionalTags?: boolean;
} = {}) {
  const data = new BlueData();
  const properties = data.getProjectProperties();
  properties.sampleRate = properties.diskSampleRate = String(sampleRate);
  properties.ksmps = properties.diskKsmps = String(quantum);
  properties.channels = properties.diskChannels = '2';
  properties.useZeroDbFS = properties.diskUseZeroDbFS = true;
  properties.zeroDbFS = properties.diskZeroDbFS = '1';
  const tempoMap = data.getScore().getTimeContext().getTempoMap();
  tempoMap.setTempoPoint(0, 0, tempo, CurveType.CONSTANT);
  tempoMap.setEnabled(true);

  const mixer = data.getMixer();
  mixer.setEnabled(mixing);
  mixer.setPanningEnabled(false);
  mixer.setExtraRenderTime(0.48);

  const group = new TrackLayerGroup();
  group.setUniqueId('orchestra-fixture-group');
  group.setName('Orchestra fixture');
  data.getScore().push(group);
  const drumTrack = addTrack(group, 'orchestra-fixture-drums', 'Drums');
  const leadTrack = addTrack(group, 'orchestra-fixture-lead', 'Lead');
  const drumId = '1';
  const leadId = sparse ? '100' : '2';
  const arrangement = data.getArrangement();
  const drums = new GenericInstrument();
  drums.setName('Drum pulse');
  drums.setText(orchestraTestBodies.drums);
  arrangement.addInstrumentWithId(drums, drumId);
  addSourceChannel(data, drumId, drumId);
  const lead = new GenericInstrument();
  lead.setName('Sustaining lead');
  lead.setText(orchestraTestBodies.lead);
  let leadStrip: Channel | undefined;
  if (includeLead) {
    if (embeddedLead) {
      leadTrack.setInstrument(lead);
      leadStrip = addSourceChannel(data, leadTrack.getName(), leadTrack.getUniqueId());
    } else {
      arrangement.addInstrumentWithId(lead, leadId);
      leadStrip = addSourceChannel(data, renamedStrip ? 'Renamed lead' : leadId, leadId);
    }
  }
  if (statefulMixer && leadStrip) {
    const send = new Send();
    send.setSendChannel('Orchestra Return');
    send.setLevel(0.375);
    leadStrip.getPostEffects().push(send);
    const returned = new Channel();
    returned.setName('Orchestra Return');
    const delay = new Effect();
    delay.setName('Orchestra Echo');
    delay.setStyle(UDOStyle.CLASSIC);
    delay.setCode(
      'aMemoryL delayr 0.24\naTapL deltap 0.064\ndelayw ain1 + aTapL * 0.5\n' +
        'aMemoryR delayr 0.24\naTapR deltap 0.096\ndelayw ain2 + aTapR * 0.5\n' +
        'aout1 = aTapL\naout2 = aTapR',
    );
    returned.getPreEffects().push(delay);
    mixer.getSubChannels().push(returned);
  }

  // These onsets straddle editFrame by one block, land exactly on it, and
  // overlap both the first sustained voice and an identical fractional p1.
  const fractional = `${leadId}.125`;
  const otherFractional = differentFractionalTags ? `${leadId}.25` : fractional;
  drumTrack.push(
    makeSound('Score drum', 300, [
      [0, 8, drumId, 0.125],
      [127, 5, drumId, -0.25],
      [128, 4, drumId, 0.375],
      [160, 11, drumId, 0.125],
      [290, 10, drumId, 0.0625],
    ]),
  );
  if (includeLead) {
    leadTrack.push(
      makeSound('Score lead', 1024, [
        [16, 160, fractional, 220, 0.125],
        [127, 9, fractional, 331, 0.1875],
        [128, 32, fractional, 247, 0.25],
        [129, 21, otherFractional, 277, 0.125],
        [252, 32, fractional, 294, 0.125],
        [384, 32, fractional, 263, 0.125],
        [512, 32, fractional, 297, 0.125],
        [720, 32, fractional, 277, 0.125],
        [960, 32, fractional, 313, 0.125],
      ]),
    );
  }

  const sceneId = 'orchestra-fixture-scene';
  const leadClipId = 'orchestra-fixture-lead-clip';
  const drumClipId = 'orchestra-fixture-drum-clip';
  const clips = data.getClips();
  clips.scenes.push({ id: sceneId, name: 'Orchestra fill', color: '#536e91', cells: [] });
  const target = { groupId: group.getUniqueId(), mode: 'loop' as const, kind: 'clip' as const };
  clips.setCell(sceneId, {
    ...target,
    id: drumClipId,
    trackId: drumTrack.getUniqueId(),
    item: makeSound('Clip drum', 64, [
      [0, 5, drumId, 0.625],
      [17, 7, drumId, -0.125],
    ]),
  });
  if (includeLead) {
    clips.setCell(sceneId, {
      ...target,
      id: leadClipId,
      trackId: leadTrack.getUniqueId(),
      item: makeSound('Clip lead', 64, [
        [0, 40, fractional, 311, 0.3125],
        [16, 16, fractional, 349, 0.1875],
      ]),
    });
  }

  return {
    data,
    group,
    drumTrack,
    leadTrack,
    drums,
    lead,
    leadStrip,
    drumId,
    leadId,
    sceneId,
    leadClipId,
    drumClipId,
  };
}
