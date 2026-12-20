// Author voices through the MIT TypeScript model, fixing only generated IDs.
// No ROM patches, serialized CSD, or legacy Java source are embedded.
import { readFileSync } from 'node:fs';
import { referenceRequire } from './reference-build.mjs';
const { BlueX7 } = referenceRequire('instruments/blue-x7.js');
const { AutomationCurve } = referenceRequire('automation/parameter.js');

export function blueX7Cases({ add, canonical, rejectSubset }) {
  const voice = (id, algorithm, edit = () => {}) => {
    const v = new BlueX7();
    v.getParameters().forEach((p, i) => p.setUniqueId('voice-' + id + '-' + i));
    v.applyFixedValue('common.algorithm', algorithm);
    v.applyFixedValue('operator.2.detune', -7);
    v.setOperatorEnabled(2, false);
    v.setPitchEnvelopePoint(1, { rate: 17, level: 25 });
    edit(v);
    return `<instrumentAssignment arrangementId="${id}" isEnabled="true">${v.saveAsXML().toXml()}</instrumentAssignment>`;
  };
  const voices = (items) =>
    canonical
      .replace('</arrangement>', items + '</arrangement>')
      .replace('i1 0 2 440 0.2', 'i2 0 2 440 90');
  const first = voice(2, 1);
  const sysex = (file) => [
    ...readFileSync(
      new URL(
        '../../packages/blue-data/src/instruments/blue-x7/test-fixtures/' + file + '.syx',
        import.meta.url,
      ),
    ),
  ];
  const single = sysex('single-voice');
  const bank = sysex('voice-bank');
  const step = (edit, options = {}) => ({
    op: { type: 'blueX7', target: '2', edit },
    outcome: 'blueX7',
    ...options,
  });
  const control = { type: 'setControl', key: 'common.algorithm', value: 6 };
  add('BlueX7 edit, post code and reviewed SysEx voices', voices(first), {
    arrangementSteps: [
      step(control),
      step(control, { outcome: null }),
      step({ type: 'setEnvelopePoint', operator: 0, stage: 1, rate: 75, level: 66 }),
      step({ type: 'setEnvelopePoint', stage: 1, rate: 45, level: 55 }),
      {
        edit: {
          target: '2',
          text: '; after voice\nblueMixerOut aout, aout',
          comment: 'Voice & metadata',
        },
      },
      step({ type: 'importSysex', bytes: bank, slot: 32 }, { outcome: null, reject: true }),
      step({ type: 'importSysex', bytes: bank, slot: 1 }),
      step({ type: 'importSysex', bytes: single }),
    ],
  });
  add('BlueX7 direct controls and inline algorithm', voices(first));
  add('BlueX7 shared module and offset controls', voices(first + voice(3, 32)));
  add(
    'BlueX7 legacy complete voice without controls',
    voices(first.replace(/<parameterList>[\s\S]*?<\/parameterList>/, '')),
    { legacyX7: 1 },
  );
  const automated = (id, feedback) =>
    voice(id, id - 1, (v) => {
      const controls = new Map(v.getParameters().map((p) => [p.getName(), p]));
      const active = controls.get('common.feedback');
      active.setFixedValue(7); // The authoritative voice value is still zero.
      active.setAutomationEnabled(true);
      active.setLineColor(-10200);
      active.setPoints([
        { time: 0, value: feedback + 0.25 },
        { time: 1, value: feedback + 2.25 },
      ]);
      const next = controls.get('operator.2.detune');
      next.setAutomationEnabled(true);
      next.setCurve(AutomationCurve.STEP);
      next.setPoints([
        { time: 0, value: -6.5 },
        { time: 1, value: -3.5 },
      ]);
    });
  const clip = (xml) =>
    voices(xml)
      .replace(
        /<renderStartTime>[^<]*<\/renderStartTime>/,
        '<renderStartTime>0.5</renderStartTime>',
      )
      .replace('i2 0 2 440 90', 'i2 0 2 440 90\ni3 1 1 660 88');
  const two = automated(2, 2) + automated(3, 3);
  add('BlueX7 independent active and next-note automation', clip(two));
  add(
    'BlueX7 partial controls keep the retained automation identity',
    voices(
      automated(2, 2).replace(/<parameter [^>]*>[\s\S]*?<\/parameter>/g, (entry) =>
        entry.includes('name="common.feedback"') ? entry : '',
      ),
    ),
    { legacyX7: 1, retainedX7Ids: [1] },
  );
  rejectSubset(
    'BlueX7 invalid integer resolution',
    voices(first.replace('bdresolution="1"', 'bdresolution="1.0"')),
  );
  rejectSubset('BlueX7 invalid control domain', voices(first.replace('max="32.0"', 'max="31.0"')));
  rejectSubset(
    'BlueX7 unordered automation',
    voices(automated(2, 2).replace('x="1.0"', 'x="-1.0"')),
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
