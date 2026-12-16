import { BlueData } from '../../../blue-data/src/blue-data';
import { GenericInstrument } from '../../../blue-data/src/instruments/generic-instrument';
import { Channel } from '../../../blue-data/src/mixer/channel';
import { Effect } from '../../../blue-data/src/mixer/effect';
import type { Mixer } from '../../../blue-data/src/mixer/mixer';
import { Send } from '../../../blue-data/src/mixer/send';
import { createSharedPlaybackProject } from '../../../blue-data/src/test-support/shared-playback-project';

export const mixerGestures = ['reorder', 'add', 'remove', 'undo', 'redo'] as const;

export function coldStereoEffect() {
  const effect = new Effect();
  effect.setName('Cold crossfeed');
  effect.setCode('aout1 = ain1 * 0.875 + ain2 * 0.125\naout2 = ain2 * 0.9375 - ain1 * 0.0625');
  return effect;
}

/** The same 48 active stereo effects and original input feed both sides of each device pair. */
export function liveMixerWorkload(sampleRate: 44100 | 48000 = 48000) {
  const { data } = createSharedPlaybackProject({ sampleRate, stemPath: 'stem.wav' });
  const mixer = data.getMixer();
  const sources = mixer.getChannels();
  const rows = [
    sources[0]!.getPreEffects(),
    sources[0]!.getPostEffects(),
    sources[1]!.getPreEffects(),
    sources[1]!.getPostEffects(),
    sources[2]!.getPreEffects(),
    sources[2]!.getPostEffects(),
    mixer.getSubChannels()[0]!.getPreEffects(),
    mixer.getMaster().getPostEffects(),
  ];
  rows.forEach((chain, row) => {
    const existing = chain.filter((entry) => entry instanceof Effect).length;
    for (let n = existing; n < 6; n++) {
      const effect = new Effect();
      effect.setName('Delay ' + (row + 1) + '.' + (n + 1));
      const lag = (48 + n * 4 + row) / sampleRate;
      effect.setCode(
        [
          'aTapL delay ain1, ' + lag,
          'aTapR delay ain2, ' + (lag + 16 / sampleRate),
          'aout1 = ain1 * 0.875 + aTapL * 0.125',
          'aout2 = ain2 * 0.875 + aTapR * 0.125',
        ].join('\n'),
      );
      chain.push(effect);
    }
  });
  // Put an existing post-fader send between Delay 2.3 and 2.4.
  const tapped = sources[0]!.getPostEffects();
  const tap = tapped.findIndex((entry) => entry instanceof Send);
  if (tap < 0) throw new Error('Missing routed send in the physical mixer workload.');
  tapped.splice(3, 0, ...tapped.splice(tap, 1));
  data.setRenderEndTime(32);
  return data;
}

/** Reconstruct authored intent independently of the candidate's slot numbers and program. */
export function acceptedMixerSnapshots(data: BlueData): Mixer[] {
  const mixer = data.getMixer().deepCopy('history') as Mixer;
  const source = mixer.getChannels().find((channel) => channel.getAssociation() === '1')!;
  const tapped = source.getPostEffects();
  const send = tapped.findIndex((entry) => entry instanceof Send);
  const before = tapped[send - 1];
  if (!(before instanceof Effect) || before.getName() !== 'Delay 2.3')
    throw new Error('Wrong send order in original project');
  const snapshots: Mixer[] = [];
  const capture = () => snapshots.push(mixer.deepCopy('history') as Mixer);
  tapped.splice(send - 1, 1);
  tapped.splice(send, 0, before);
  capture();
  mixer.getMaster().getPreEffects().push(coldStereoEffect());
  capture();
  const pre = source.getPreEffects();
  const removed = pre.shift();
  if (!(removed instanceof Effect) || removed.getName() !== 'Delay 1.1')
    throw new Error('Wrong removed effect in original project');
  capture();
  pre.unshift(removed);
  capture();
  pre.shift();
  capture();
  return snapshots;
}

// Compile a different body without changing the signal expected by the
// independent disk replay. The native receipt proves that Apply occurred.
export function routingApplyBody(data: BlueData) {
  const instrument = data.getArrangement().getInstrumentById('1');
  if (!(instrument instanceof GenericInstrument))
    throw new Error('Missing routing fixture instrument 1.');
  const source = instrument.getText();
  const replacement = source.replace(
    'blueMixerOut aTone,',
    'aTone = aTone * 1\nblueMixerOut aTone,',
  );
  if (source === replacement) throw new Error('Unexpected routing fixture source.');
  return replacement;
}

export const routeGestures = [
  'add-room',
  'retarget',
  'nest',
  'undo-nest',
  'redo-nest',
  'remove-room',
  'undo-remove',
] as const;

// Keep every delay running. Only change paths, including the implicit repair
// of the existing Send when Room disappears. No native slot data enters replay.
export function acceptedRouteSnapshots(data: BlueData): Mixer[] {
  const mixer = data.getMixer().deepCopy('history') as Mixer;
  const send = mixer
    .getChannels()
    .find((channel) => channel.getAssociation() === '1')!
    .getPostEffects()
    .find((entry) => entry instanceof Send);
  if (!(send instanceof Send) || send.getSendChannel() !== 'Shared Reverb')
    throw Error('Expected the original Reverb Send.');
  const room = new Channel();
  room.setName('Room');
  const snapshots: Mixer[] = [];
  const capture = () => snapshots.push(mixer.deepCopy('history') as Mixer);
  mixer.getSubChannels().push(room);
  capture();
  send.setSendChannel('Room');
  capture();
  for (const destination of ['Shared Reverb', 'Master', 'Shared Reverb']) {
    room.setOutChannel(destination);
    capture();
  }
  mixer.getSubChannels().pop();
  send.setSendChannel('Master');
  capture();
  mixer.getSubChannels().push(room);
  send.setSendChannel('Room');
  capture();
  return snapshots;
}
