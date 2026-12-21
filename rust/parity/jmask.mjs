// Electron uses ambient Math.random for Heap, separate from its seeded Java
// stream. Supply Rust's reproducible shuffle stream only during the synchronous
// reference call, without altering the host's random source after it returns.
export function withHeapDraws(run) {
  const original = Math.random;
  let state = BigInt.asUintN(64, -327n) ^ 0x6a09e667f3bcn;
  const bits = (count) => {
    state = (state * 0x5deece66dn + 11n) & ((1n << 48n) - 1n);
    return state >> (48n - count);
  };
  Math.random = () => Number((bits(26n) << 27n) + bits(27n)) / 2 ** 53;
  try {
    return run();
  } finally {
    Math.random = original;
  }
}

// Author small fields directly so XML defaults, draw order and the complete
// generated score are compared to live @blue/data on each target.
export function jmaskCases({ add, place, seeded, param, rejectSubset }) {
  for (const seed of ['+9223372036854775807', '-9223372036854775808']) {
    add('JMask signed64 seed ' + seed, place(seeded.replace('<seed>-327', '<seed>' + seed)));
  }
  rejectSubset(
    'JMask seed overflow',
    place(seeded.replace('<seed>-327', '<seed>9223372036854775808')),
  );
  const original = param('Random', '<min>200</min><max>500</max>');
  const project = (kind, body, modifiers = '', mode = 2) =>
    place(
      seeded
        .replace(original, param(kind, body).replace('</parameter>', modifiers + '</parameter>'))
        .replace('<generationMode>2', '<generationMode>' + mode),
    );
  const table = (id = '', low = 0.25, high = 0.75) =>
    '<table' +
    (id ? ' tableId="' + id + '"' : '') +
    '><min>0</min><max>10</max><points><point time="0" value="' +
    low +
    '"/><point time="1" value="' +
    high +
    '"/></points></table>';
  const mask =
    '<mask><enabled>true</enabled><low>2</low><high>8</high><highTableEnabled>true</highTableEnabled>' +
    table('highTable', 9, 5) +
    '</mask>';
  const quantizer =
    '<quantizer><enabled>true</enabled><gridSize>0.125</gridSize><strength>0.5</strength><offset>0.25</offset></quantizer>';
  const accumulator = (mode) =>
    '<accumulator><mode>' +
    mode +
    '</mode><enabled>true</enabled><initialValue>1</initialValue><high>10</high><low>0</low></accumulator>';
  add(
    'JMask segment tones',
    project('Segment', table('', 220, 440).replace('<max>10', '<max>440')).replace(
      'i1 0 2 440 0.2',
      '; JMask only',
    ),
  );
  for (let mode = 0; mode <= 3; mode++) {
    add('JMask accumulator ' + mode, project('Constant', '<value>4</value>', accumulator(mode)));
  }
  for (let shape = 0; shape < 8; shape++) {
    const base =
      '<oscillatorType>' +
      shape +
      '</oscillatorType><phaseInit>0.125</phaseInit><frequency>0.25</frequency>';
    add('JMask oscillator ' + shape, project('Oscillator', base));
    add(
      'JMask mapped oscillator ' + shape,
      project(
        'Oscillator',
        base + '<freqTableEnabled>true</freqTableEnabled>' + table(),
        mask + quantizer + accumulator(1),
      ),
    );
  }
  add(
    'JMask legacy integration',
    project('Oscillator', '<freqTableEnabled>true</freqTableEnabled>' + table(), '', 1),
  );
  add(
    'JMask legacy duplicated endpoint',
    project(
      'Oscillator',
      '<oscillatorType>2</oscillatorType><freqTableEnabled>true</freqTableEnabled>' +
        table('', 0.5, 0.5).replace('</points>', '<point time="1" value="1"/></points>'),
      '',
      1,
    )
      .replace('<value>0.5</value>', '<value>1</value>')
      .replace(
        '<soundObject type="blue.soundObject.JMask">',
        '<soundObject type="blue.soundObject.JMask"><subjectiveDuration>2</subjectiveDuration>',
      ),
  );
  add('JMask empty segment', project('Segment', '<table/>'));
  add('JMask empty item list', project('ItemList', '<listItems/>'));
  for (let type = 0; type < 3; type++) {
    add(
      'JMask segment ' + type,
      project(
        'Segment',
        table().replace('<points>', '<interpolationType>' + type + '</interpolationType><points>'),
        quantizer,
      ),
    );
    add(
      'JMask item list ' + type,
      project(
        'ItemList',
        '<listType>' +
          type +
          '</listType><index>1</index><direction>1</direction><listItems><item>7</item><item>3</item><item>6</item></listItems>',
      ),
    );
  }
  // A random list and random generator share one Java stream across fields.
  // The singleton list must consume no draw before the later random field.
  const randomList = (items) =>
    param(
      'ItemList',
      '<listType>2</listType><listItems>' +
        items.map((item) => '<item>' + item + '</item>').join('') +
        '</listItems>',
    );
  for (const [name, items] of [
    ['multiple', [7, 3, 6]],
    ['singleton', [7]],
    ['empty', []],
  ]) {
    add(
      'JMask shared random stream ' + name,
      place(seeded.replace(original, randomList(items) + original)),
    );
  }
  add(
    'JMask controlled heap order',
    place(
      seeded
        .replace(
          original,
          param(
            'ItemList',
            '<listType>3</listType><listItems><item>7</item><item>3</item><item>6</item></listItems>',
          ),
        )
        .replace(
          '<soundObject type="blue.soundObject.JMask">',
          '<soundObject type="blue.soundObject.JMask"><subjectiveDuration>3</subjectiveDuration>',
        ),
    ),
    { controlledHeap: true },
  );
  const slots = [
    'Uniform',
    'Linear',
    'Triangle',
    'Exponential',
    'Gaussian',
    'Cauchy',
    'Beta',
    'Weibull',
  ];
  const all = slots
    .map((kind) => '<probabilityGenerator type="blue.soundObject.jmask.probability.' + kind + '"/>')
    .join('');
  for (const [i, slot] of slots.entries()) {
    add(
      'JMask probability ' + slot,
      project('Probability', '<selectedIndex>' + i + '</selectedIndex>' + all),
    );
  }
  for (const [label, xml] of [
    ['missing Segment table', project('Segment', '')],
    ['reversed points', project('Segment', table().replace('time="1"', 'time="-1"'))],
    [
      'invalid item index',
      project('ItemList', '<index>1</index><listItems><item>1</item></listItems>'),
    ],
    ['empty probability slots', project('Probability', '')],
    ['invalid probability order', project('Probability', all.replace('Linear', 'Triangle'))],
    ['incompatible mask', project('Constant', '', mask)],
    ['zero grid', project('Random', '', quantizer.replace('0.125', '0'))],
  ])
    rejectSubset('JMask ' + label, xml);
}

// Unlike project fixtures, these enter the standalone loader without a project version.
export const jmaskResources = [
  '<generator type="Oscillator"><frequency>2</frequency></generator><mask><enabled>true</enabled><high>5</high></mask>',
  '<generator type="Segment"><table><points><point time="0" value="0.125"/><point time="1" value="0.875"/></points></table></generator><quantizer><enabled>true</enabled><gridSize>0.25</gridSize></quantizer>',
  '<generator type="ItemList"><listType>3</listType><listItems><item>2</item><item>8</item></listItems></generator><accumulator><enabled>true</enabled><initialValue>2</initialValue></accumulator>',
  '<generator type="Probability">' +
    ['Uniform', 'Linear', 'Triangle', 'Exponential', 'Gaussian', 'Cauchy', 'Beta', 'Weibull']
      .map((k) => '<probabilityGenerator type="' + k + '"/>')
      .join('') +
    '</generator>',
].map((field) => [
  'soundObject',
  '<soundObject type="blue.soundObject.JMask"><field>' +
    '<parameter><generator type="Constant"><value>1</value></generator></parameter>'.repeat(3) +
    '<parameter name="frequency">' +
    field +
    '</parameter></field></soundObject>',
]);
