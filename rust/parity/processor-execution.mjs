// Same authored score, independent Electron and Rust execution at each scope.
const processor = (kind, fields = '') =>
  `<noteProcessor type="blue.noteProcessor.${kind}Processor">${fields}</noteProcessor>`;
const chain = (...members) => `<noteProcessorChain>${members.join('')}</noteProcessorChain>`;
const field = (kind, value, index = 4) =>
  processor(kind, `<pfield>${index}</pfield><value>${value}</value>`);
const random = (kind, min, max, seed, seedUsed = true) =>
  processor(
    kind,
    `<pfield>4</pfield><min>${min}</min><max>${max}</max><seedUsed>${seedUsed}</seedUsed><seed>${seed}</seed>`,
  );
const phrase = (notes, processors = '') =>
  '<soundObject type="blue.soundObject.GenericScore"><subjectiveDuration>4</subjectiveDuration>' +
  `<timeBehavior>2</timeBehavior>${processors}<score>${notes}</score></soundObject>`;
const notes = 'i1 0 1 100 0.125 8.00\ni1 1 0.5 200 0.25 8.01\ni1 3 0.25 300 0.5 9.02';
const edited = {
  title: 'Edited processor scope fixture',
  scoreText: 'i1 0 0.5 500 0.5 8.02\ni1 0.5 1 400 0.25 8.00\ni1 2 0.5 250 0.125 9.01',
};

export function processorExecutionCases({ add, canonical, replace }) {
  const project = ({
    score = '',
    group = '',
    layer = '',
    placement = '',
    scoreText = notes,
    siblings = '',
    extraLayers = '',
    extraGroups = '',
  } = {}) =>
    replace(
      canonical,
      /^(  <score[^>]*>)[\s\S]*?^  <\/score>$/m,
      '$1' +
        score +
        '<soundObject type="blue.soundObject.PolyObject"><name>Processor group</name>' +
        '<subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>' +
        group +
        '<soundLayer name="Processor layer">' +
        layer +
        phrase(scoreText, placement) +
        siblings +
        '</soundLayer>' +
        extraLayers +
        '</soundObject>' +
        extraGroups +
        '</score>',
    );

  const tuning = processor(
    'Tuning',
    '<pfield>6</pfield><scale><scaleName>Rational fixture</scaleName>' +
      '<baseFrequency>256</baseFrequency><octave>2</octave>' +
      '<ratios><ratio>1</ratio><ratio>1.25</ratio><ratio>1.5</ratio></ratios></scale>',
  );
  const families = [
    ['Add', field('Add', 12.5)],
    ['Multiply', field('Multiply', 1.25)],
    ['Equals', field('Equals', '321.00')],
    ['Inversion', field('Inversion', 500)],
    ['PchAdd', field('PchAdd', 3, 6)],
    ['PchInversion', field('PchInversion', '8.02', 6)],
    ['Switch', processor('Switch', '<pfield1>4</pfield1><pfield2>5</pfield2>')],
    ['Tuning', tuning],
    ['SubList', processor('SubList', '<start>1</start><end>2</end>')],
    ['Rotate', processor('Rotate', '<noteIndex>2</noteIndex>')],
    ['Retrograde', processor('Retrograde')],
    ['RandomAdd', random('RandomAdd', -2.5, 3.125, '-9223372036854775808')],
    ['RandomMultiply', random('RandomMultiply', 0.5, 1.5, '9223372036854775807')],
    [
      'LineAdd',
      processor('LineAdd', '<pfield>4</pfield><lineAddString>0 1\n1 2.5\t2 -1.25</lineAddString>'),
    ],
    [
      'LineMultiply',
      processor(
        'LineMultiply',
        '<pfield>4</pfield><lineMultiplyString>0 1\n1 1.5\t2 0.5</lineMultiplyString>',
      ),
    ],
    ['TimeWarp', processor('TimeWarp', '<timeWarpString>0 120\n1 60\t3 120</timeWarpString>')],
  ];
  for (const scope of ['score', 'group', 'layer', 'placement']) {
    for (const [kind, row] of families) {
      add(`processor execution ${scope} ${kind}`, project({ [scope]: chain(row) }), {
        change: edited,
      });
    }
  }

  add(
    'processor execution noncommuting scopes and sibling paths',
    project({
      scoreText: 'i1 0 1 10 0.125',
      placement: chain(field('Add', 3), field('Multiply', 2)),
      layer: chain(field('Multiply', 3)),
      group: chain(field('Add', 7)),
      score: chain(field('Multiply', 4), field('Add', 5)),
      siblings: phrase('i1 1 1 20 0.25'),
      extraLayers: `<soundLayer name="No layer chain">${phrase('i1 3 1 30 0.5')}</soundLayer>`,
    }),
    {
      change: edited,
      csdIncludes: ['i1\t0.0\t1\t345\t0.125', 'i1\t1.0\t1\t273\t0.25', 'i1\t3.0\t1\t153\t0.5'],
    },
  );

  add(
    'processor execution Track layer between placement and score',
    project({
      scoreText: 'i1 0 1 55 0.125',
      score: chain(field('Add', 1000)),
      extraGroups:
        '<trackLayerGroup name="Processor tracks" uniqueId="processor-group"><tracks>' +
        '<track name="Processor track" uniqueId="processor-track">' +
        chain(field('Multiply', 3)) +
        phrase('i1 2 1 440 0.25', chain(field('Add', 10))) +
        '</track></tracks></trackLayerGroup>',
    }),
    { change: edited, csdIncludes: ['i1\t0.0\t1\t1055\t0.125', 'i1\t2.0\t1\t2350\t0.25'] },
  );

  const python = processor('Python', '<code>  # retained inactive source  \n</code>');
  const missingScale = processor(
    'Tuning',
    '<pfield>6</pfield><scale>scales/processor-parity-missing.scl</scale>',
  );
  const presets =
    '<noteProcessorChainMap><npc name="Unused processor preset">' +
    chain(
      field('Equals', 17),
      random('RandomAdd', -2, 5, '-42', false),
      random('RandomMultiply', 0.5, 2, '919', false),
      missingScale,
      python,
    ) +
    '</npc></noteProcessorChainMap>';
  add(
    'processor execution unused preset and muted source stay inert',
    replace(
      project({
        scoreText: 'i1 0 1 440 0.125 8.00',
        extraLayers:
          '<soundLayer name="Inactive processor chain" muted="true">' +
          chain(missingScale, python) +
          phrase('i1 2 1 880 0.5 8.00', chain(python)) +
          '</soundLayer>',
      }),
      '<noteProcessorChainMap/>',
      presets,
    ),
    { change: edited, csdIncludes: ['i1\t0.0\t1\t440\t0.125\t8.00'] },
  );
  for (const scope of ['score', 'group', 'layer', 'placement']) {
    add(
      `processor execution ${scope} rejects missing Python host`,
      project({ [scope]: chain(python) }),
      {
        requiresHost: true,
      },
    );
  }
  add('processor execution active missing scale', project({ placement: chain(missingScale) }), {
    requiresHost: true,
  });

  add(
    'processor execution active unseeded random unavailable to portable rendering',
    project({ placement: chain(random('RandomAdd', -2, 5, '-42', false)) }),
    { requiresHost: true },
  );

  add(
    'processor execution valid line rejects a later note before its first knot',
    project({
      scoreText: 'i1 1 1 100 0.125',
      placement: chain(
        processor('LineAdd', '<pfield>4</pfield><lineAddString>1 2 2 4</lineAddString>'),
      ),
    }),
    { change: edited, compile: 'invalidEdit' },
  );
}
