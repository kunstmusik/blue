import { BlueData } from '../blue-data';
import { GenericInstrument } from '../instruments/generic-instrument';
import { Channel } from '../mixer/channel';
import { Effect } from '../mixer/effect';
import { Send } from '../mixer/send';
import { UDOStyle } from '../opcodes/udo-style';
import { AudioClip } from '../score/audio/audio-clip';
import { createAudioLayoutManifest } from '../score/audio/audio-layout';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { buildWavBytes } from '../test-support/audio-fixtures';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';

/** Builds a short render with a ringing insert and an independent return and Master. */
export function makeLiveMixerFixture(width = 2) {
  const data = new BlueData();
  const props = data.getProjectProperties();
  props.sampleRate = props.diskSampleRate = '48000';
  props.ksmps = props.diskKsmps = '16';
  props.channels = props.diskChannels = String(width);
  props.useZeroDbFS = props.diskUseZeroDbFS = true;
  props.zeroDbFS = props.diskZeroDbFS = '1';
  const mixer = data.getMixer();
  mixer.setEnabled(true);
  mixer.setPanningEnabled(false);

  const lanes = Array.from({ length: width }, (_, index) => index + 1);
  const source = (number: number, frequencies: number[]) => {
    const instrument = new GenericInstrument();
    instrument.setName(`Source ${number}`);
    instrument.setText(
      [
        ...lanes.map(
          (channel) =>
            `aSrc${channel} oscili 0.125, ${frequencies[(channel - 1) % frequencies.length]}`,
        ),
        `blueMixerOut ${lanes.map((channel) => `aSrc${channel}`).join(', ')}`,
      ].join('\n'),
    );
    data.getArrangement().addInstrumentWithId(instrument, String(number));
    const channel = new Channel();
    channel.setName(String(number));
    mixer.getChannels().push(channel);
    return channel;
  };
  const makeEffect = (name: string, body: (channel: number) => string, style = UDOStyle.MODERN) => {
    const effect = new Effect();
    effect.setName(name);
    effect.setStyle(style);
    effect.setNumIns(width);
    effect.setNumOuts(width);
    effect.setCode(lanes.map(body).join('\n'));
    return effect;
  };
  const makeEcho = (name: string, delay: number) =>
    makeEffect(
      name,
      (channel) =>
        [
          `aMemory${channel} delayr 0.04`,
          `aTap${channel} deltap ${delay * channel}`,
          `delayw ain${channel} + aTap${channel} * 0.625`,
          `aout${channel} = ain${channel} + aTap${channel}`,
        ].join('\n'),
      UDOStyle.CLASSIC,
    );

  const channel = source(1, [733, 971]);
  const steady = source(2, [181, 223]);
  const echo = makeEcho('Echo', 0.002);
  const shape = makeEffect('Shape', (lane) => `aout${lane} = ain${lane} * ain${lane} * 2`);
  const send = new Send();
  send.setSendChannel('Return');
  send.setLevel(0.5);
  channel.getPreEffects().push(echo, send, shape);
  steady
    .getPostEffects()
    .push(makeEffect('Untouched', (lane) => `aout${lane} = ain${lane} * 0.25`));
  const returned = new Channel();
  returned.setName('Return');
  returned.getPreEffects().push(makeEffect('Return', (lane) => `aout${lane} = ain${lane} * -0.5`));
  mixer.getSubChannels().push(returned);
  const master = mixer.getMaster();
  master.getPostEffects().push(makeEcho('Master Echo', 0.004));
  data.getGlobalOrcSco().setGlobalSco('i 1 0 0.027\ni 2 0 0.064');
  return { data, channel, steady, echo, send, shape, returned, master, makeEffect };
}

/** Builds a verified mono Track with impulses on the edit and tail-expiry sample frames. */
export function makeLiveMixerMonoFixture(filePath: string) {
  const data = new BlueData();
  const properties = data.getProjectProperties();
  properties.sampleRate = properties.diskSampleRate = '48000';
  properties.ksmps = properties.diskKsmps = '16';
  properties.channels = properties.diskChannels = '2';
  properties.useZeroDbFS = properties.diskUseZeroDbFS = true;
  properties.zeroDbFS = properties.diskZeroDbFS = '1';

  const frame = 384;
  const expiry = frame + 480_000;
  const frameCount = expiry + 64;
  const bytes = buildWavBytes(1, 48_000, 16, frameCount);
  const pcm = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  for (const impulse of [0, frame, expiry - 16, expiry]) {
    pcm.setInt16(44 + impulse * 2, 8192, true);
  }

  const audio = new AudioClip();
  audio.setAudioFile(filePath);
  audio.setStartTime(TimePosition.beats(0));
  audio.setSubjectiveDuration(TimeDuration.beats(frameCount / 48_000));
  const group = new TrackLayerGroup();
  const track = group.newLayerAt(0);
  track.setUniqueId('pulse-track');
  track.push(audio);
  data.getScore().push(group);

  const channel = new Channel();
  channel.setAssociation(track.getUniqueId());
  channel.setName('Pulse Track');
  channel.setPan(0.25);
  const mixer = data.getMixer();
  mixer.setEnabled(true);
  mixer.setPanningEnabled(true);
  mixer.getChannels().push(channel);

  const manifest = createAudioLayoutManifest(
    new Map([
      [filePath, { filePath, channels: 1, status: 'verified', sampleRate: 48_000, frameCount }],
    ]),
  );
  return { data, channel, bytes, manifest, frame, expiry };
}
