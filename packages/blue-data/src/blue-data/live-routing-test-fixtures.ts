import { GenericInstrument } from '../instruments/generic-instrument';
import { Channel } from '../mixer/channel';
import { Effect } from '../mixer/effect';
import { Send } from '../mixer/send';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { GenericScore } from '../sound-objects/generic-score';
import { PianoRoll } from '../sound-objects/piano-roll';
import { PianoNote } from '../sound-objects/piano-roll/piano-note';
import type { PolyObject } from '../sound-objects/poly-object';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { TimeDuration } from '../time/time-duration';
import { makeLiveMixerFixture } from './live-mixer-test-fixtures';

export type RoutingFixtureKind = 'dry' | 'two-returns' | 'named-writer' | 'delay-tail';

function addReturn(name: string, out = 'Master'): Channel {
  const channel = new Channel();
  channel.setName(name);
  channel.setOutChannel(out);
  return channel;
}

function addSend(channel: Channel, target: string, amount: number, pre = false): Send {
  const send = new Send();
  send.setSendChannel(target);
  send.setLevel(amount);
  (pre ? channel.getPreEffects() : channel.getPostEffects()).push(send);
  return send;
}

function makeRoomEffect(delay: boolean): Effect {
  const effect = new Effect();
  effect.setName(delay ? 'Routing Fixture Delay' : 'Routing Fixture ReverbSC');
  effect.setCode(
    delay
      ? 'aout1 delay ain1, 0.003\naout2 delay ain2, 0.005'
      : 'aout1, aout2 reverbsc ain1, ain2, 0.6, 4500',
  );
  return effect;
}

/** Fresh deterministic Orchestra and Track sources for routing and disk comparisons. */
export function makeLiveRoutingFixture(kind: RoutingFixtureKind = 'dry') {
  const base = makeLiveMixerFixture();
  const { data, channel: lead, steady, master, makeEffect } = base;
  const mix = data.getMixer();
  mix.getSubChannels().length = 0;
  for (const strip of [lead, steady, master]) {
    strip.getPreEffects().length = 0;
    strip.getPostEffects().length = 0;
  }

  const orchestraNotes = new GenericScore();
  orchestraNotes.setTimeBehavior(TimeBehavior.NONE);
  orchestraNotes.setSubjectiveDuration(TimeDuration.beats(0.125));
  orchestraNotes.setScoreText(data.getGlobalOrcSco().getGlobalSco());
  data.getGlobalOrcSco().setGlobalSco('');
  (data.getScore()[0] as PolyObject)[0]!.push(orchestraNotes);

  const group = new TrackLayerGroup();
  group.setName('Routing Fixture');
  data.getScore().push(group);
  const track = group.newLayerAt(0);
  track.setName('Drums');
  const voice = new GenericInstrument();
  voice.setText('aHit oscili 0.0625, 193\nblueMixerOut aHit * -1, aHit');
  track.setInstrument(voice);
  const notes = new PianoRoll();
  notes.setName('Drums pulse');
  notes.setTimeBehavior(TimeBehavior.NONE);
  notes.setSubjectiveDuration(TimeDuration.beats(0.125));
  notes.setInstrumentId('2');
  notes.setNoteTemplate('i <INSTR_ID> <START> <DUR> 0 0');
  for (const start of [0, 0.03125]) {
    const note = new PianoNote();
    note.start = start;
    note.duration = 0.015;
    note.initFields(notes.getFieldDefinitions());
    notes.addNote(note);
  }
  track.push(notes);
  const trackStrip = new Channel();
  trackStrip.setName(track.getName());
  trackStrip.setAssociation(track.getUniqueId());
  mix.getChannels().push(trackStrip);

  const room = addReturn('Room');
  const hall = addReturn('Hall', 'Room');
  const roomEffect = makeRoomEffect(kind === 'delay-tail');
  if (kind !== 'dry') {
    mix.getSubChannels().push(room);
    room.getPreEffects().push(roomEffect);
    addSend(lead, 'Room', 0.375);
    addSend(steady, 'Room', 0.125);
    if (kind === 'two-returns') {
      mix.getSubChannels().push(hall);
      hall
        .getPreEffects()
        .push(
          makeEffect('Independent polarity change', (lane) => `aout${lane} = ain${lane} * -0.25`),
        );
      addSend(trackStrip, 'Hall', 0.5, true);
    }
    if (kind === 'named-writer') {
      const voice = data.getArrangement().getInstrumentById('1');
      if (!(voice instanceof GenericInstrument)) throw new Error('Expected the generic lead.');
      voice.setText(voice.getText() + '\nblueMixerOut "Room", aSrc1 * 0.125, aSrc2 * 0.25');
    }
  }

  return { ...base, lead, room, hall, roomEffect, track, trackStrip, addSend };
}
