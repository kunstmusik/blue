// Generate an original stereo fixture with the same mixer emitter as a Blue disk export.
// Usage: node make-send-project.cjs <repository-root> <output-directory>
const { writeFileSync } = require('node:fs');
const { join, resolve } = require('node:path');
const [checkout, output] = process.argv.slice(2);
const { BlueData, GenericInstrument, Channel, Effect, Send } = require(
  join(resolve(checkout), 'packages/blue-data/dist/cjs/index.js'),
);

const data = new BlueData();
const props = data.getProjectProperties();
props.diskSampleRate = '48000';
props.diskKsmps = '16';
props.diskUseZeroDbFS = true;
props.diskZeroDbFS = '1';
data.setRenderEndTime(0.064);
const mixer = data.getMixer();
mixer.setEnabled(true);
mixer.setPanningEnabled(false);
const source = (number, body) => {
  const instrument = new GenericInstrument();
  instrument.setName('Source' + number);
  instrument.setText(body);
  data.getArrangement().addInstrumentWithId(instrument, String(number));
  const channel = new Channel();
  channel.setName(String(number));
  channel.setOutChannel('Master');
  mixer.getChannels().push(channel);
  return channel;
};
const effect = (name, code) => {
  const fx = new Effect();
  fx.setName(name);
  fx.setCode(code);
  return fx;
};
const edited = source(
  1,
  ['aLeft oscili 0.125, 733', 'aRight oscili 0.0625, 971', 'blueMixerOut aLeft, aRight'].join('\n'),
);
const steady = source(
  2,
  ['aLeft oscili 0.03125, 181', 'aRight oscili 0.0625, 223', 'blueMixerOut aLeft, aRight'].join(
    '\n',
  ),
);
const send = new Send();
send.setSendChannel('Return');
send.setLevel(0.5);
const delay = (name, left, right) =>
  effect(
    name,
    [
      'aLineL delayr 0.02',
      'aTapL deltap ' + left,
      'delayw ain1 + aTapL*0.625',
      'aLineR delayr 0.02',
      'aTapR deltap ' + right,
      'delayw ain2 + aTapR*0.375',
      'aout1 = ain1 + aTapL',
      'aout2 = ain2 + aTapR',
    ].join('\n'),
  );
const shape = effect('Shape', 'aout1 = ain1 * ain1 * 2\naout2 = ain2 * ain1 * -3');
edited.getPreEffects().push(delay('Echo', 0.002, 0.003), send, shape);
steady
  .getPostEffects()
  .push(effect('Untouched', 'aout1 = ain1 + ain2 * 0.25\naout2 = ain2 - ain1 * 0.125'));
const ret = new Channel();
ret.setName('Return');
ret.setOutChannel('Master');
ret.getPreEffects().push(effect('CrossReturn', 'aout1 = ain2 * 0.25\naout2 = ain1 * -0.5'));
mixer.getSubChannels().push(ret);
mixer
  .getMaster()
  .getPostEffects()
  .push(delay('MasterEcho', 0.004, 0.006));
data.getGlobalOrcSco().setGlobalSco('i 1 0 0.027\ni 2 0 0.04');
writeFileSync(join(output, 'generated.csd'), data.toDiskCSD());
