// Author voices through the MIT TypeScript model, fixing only generated IDs.
// No ROM patches, serialized CSD, or legacy Java source are embedded.
import { referenceRequire } from './reference-build.mjs';
const { BlueX7 } = referenceRequire('instruments/blue-x7.js');

export function blueX7Cases({ add, canonical, rejectSubset }) {
  const voice = (id, algorithm) => {
    const v = new BlueX7();
    v.getParameters().forEach((p, i) => p.setUniqueId('voice-' + id + '-' + i));
    v.applyFixedValue('common.algorithm', algorithm);
    v.applyFixedValue('operator.2.detune', -7);
    v.setOperatorEnabled(2, false);
    v.setPitchEnvelopePoint(1, { rate: 17, level: 25 });
    return `<instrumentAssignment arrangementId="${id}" isEnabled="true">${v.saveAsXML().toXml()}</instrumentAssignment>`;
  };
  const voices = (items) =>
    canonical
      .replace('</arrangement>', items + '</arrangement>')
      .replace('i1 0 2 440 0.2', 'i2 0 2 440 90');
  const first = voice(2, 1);
  add('BlueX7 direct controls and inline algorithm', voices(first));
  add('BlueX7 shared module and offset controls', voices(first + voice(3, 32)));
  add(
    'BlueX7 legacy complete voice without controls',
    voices(first.replace(/<parameterList>[\s\S]*?<\/parameterList>/, '')),
    { legacyX7: 1 },
  );
  rejectSubset(
    'BlueX7 invalid parameter identity',
    voices(first.replace('voice-2-1"', 'voice-2-0"')),
  );
  rejectSubset(
    'BlueX7 unknown voice field',
    voices(first.replace('</lfoData>', '<future/></lfoData>')),
  );
}
