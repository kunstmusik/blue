// Use the same XML at the project and standalone resource boundaries.
// Literal Equals is retention-only. Never emit unchecked text into a CSD.
const chain = (kind, fields) =>
  `<noteProcessorChain><noteProcessor type="blue.noteProcessor.${kind}Processor">${fields}</noteProcessor></noteProcessorChain>`;
const equals = (field, value) =>
  chain('Equals', `<pfield>${field}</pfield><value>${value}</value>`);
const cases = [
  ['quoted p1', equals(1, '&quot;Flute&quot;')],
  ['quoted p4', equals(4, '&quot;Flute&quot;')],
  ['quoted p5', equals(5, '&quot;Flute&quot;')],
  ['literal whitespace', equals(5, '&#9; A &amp; B &#13;&#10;')],
  ['empty replacement', equals(4, '')],
  ['unparsed replacement', equals(4, 'N/A')],
  ['missing value', chain('Equals', '<pfield>4</pfield>')],
  ['invalid nested replacement', equals(4, '<unknown/>'), true],
  ['duplicate replacement', chain('Equals', '<value>one</value><value>two</value>'), true],
  ['invalid pfield', equals(0, 'text'), true],
  ...[
    ['default bounds', '', ''],
    ['omitted end', '-1', ''],
    ['omitted start', '', '1'],
    ['start zero', '0', '1'],
    ['negative start', '-2', '1'],
    ['minimum start', '-2147483648', '1'],
    ['maximum start', '2147483647', '2147483647'],
    ['maximum end', '1', '2147483647'],
    ['reversed range', '2', '1'],
    ['start underflow', '-2147483649', '1', true],
    ['start overflow', '2147483648', '1', true],
    ['fractional start', '-1.5', '1', true],
    ['end zero', '0', '0', true],
    ['negative end', '1', '-1', true],
    ['end overflow', '1', '2147483648', true],
  ].map(([label, start, end, reject]) => [
    label,
    chain('SubList', (start && `<start>${start}</start>`) + (end && `<end>${end}</end>`)),
    reject,
    true,
  ]),
];
export const payloadResources = cases.map(([, xml, reject]) => [
  'soundObject',
  `<soundObject type="blue.soundObject.GenericScore">${xml}<score>i1 0 2 440 0.2</score></soundObject>`,
  reject,
]);
export function payloadCases({ add, canonical, replace }) {
  const notes = replace(canonical, 'i1 0 2 440 0.2', 'i1 0.5 0.25 440 0.2&#10;i1 1 1 220 0.4');
  for (const [name, xml, reject, generate] of cases) {
    add(
      'processor payload ' + name,
      replace(notes, '<noteProcessorChain/>', xml),
      generate ? { reject } : { reject, compile: null },
    );
  }
  const dormant = equals(5, '&quot;Flute&quot;');
  add(
    'processor payload dormant preset',
    replace(
      canonical,
      '<noteProcessorChainMap/>',
      `<noteProcessorChainMap><npc name="Dormant">${dormant}</npc></noteProcessorChainMap>`,
    ),
  );
}
