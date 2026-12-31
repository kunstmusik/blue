import { processorExecutionCases } from './processor-execution.mjs';

export function processorCases7({ add, canonical, replace }) {
  processorExecutionCases({ add, canonical, replace });
  const project = (kind, fields, score = '8.03 11 12') =>
    replace(
      canonical,
      '</soundLayer>',
      '<soundObject type="blue.soundObject.GenericScore"><subjectiveDuration>1</subjectiveDuration>' +
        '<noteProcessorChain><noteProcessor type="blue.noteProcessor.' +
        kind +
        'Processor">' +
        fields +
        '</noteProcessor></noteProcessorChain><score>i1 0 1 ' +
        score +
        '</score></soundObject></soundLayer>',
    );
  add('processor switch fields', project('Switch', '<pfield1>5</pfield1><pfield2>4</pfield2>'));
  add('processor tuning default', project('Tuning', ''));
  const scale = '<scaleName> A &amp; B </scaleName><octave>3</octave>';
  add(
    'processor tuning historical ratios',
    project(
      'Tuning',
      '<baseFrequency>220</baseFrequency><scale>' + scale + '<ratios>1\n 1.5</ratios></scale>',
    ),
  );
  add(
    'processor tuning embedded',
    project(
      'Tuning',
      '<scale>' + scale + '<ratios><ratio>1</ratio><ratio>1.5</ratio></ratios></scale>',
    ),
  );
  add(
    'processor tuning external',
    project('Tuning', '<scale>scales/A &amp; B.scl</scale><baseFrequency>220</baseFrequency>'),
    { compile: null },
  );
  add('processor Python inert source', project('Python', '<code>  # &amp; &lt; &#13;\n  </code>'), {
    compile: null,
  });
  for (const [kind, fields] of [
    [
      'Tuning',
      '<baseFrequency>220</baseFrequency><scale><baseFrequency>440</baseFrequency></scale>',
    ],
    ['Switch', '<pfield2>0</pfield2>'],
    ['Python', '<code>text</code><extra/>'],
  ]) {
    add('processor invalid ' + kind, project(kind, fields), { reject: true });
  }
}
