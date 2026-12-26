export function processorAliasCases({ add, canonical, replace }) {
  const proc = (type, fields = '') => `<noteProcessor type="${type}">${fields}</noteProcessor>`;
  const short = proc('AddProcessor', '<pFieldIndex>+005</pFieldIndex><value>1.0</value>');
  const full = proc('blue.noteProcessor.AddProcessor', '<pfield>5</pfield><value>1</value>');
  const test = (name, contents, reject = false) =>
    add(
      'processor alias ' + name,
      replace(
        canonical,
        '<noteProcessorChain/>',
        `<noteProcessorChain>${contents}</noteProcessorChain>`,
      ),
      { reject },
    );
  test(
    'one based',
    short +
      proc('MultiplyProcessor', '<pfield>05</pfield><value>2</value><pFieldIndex>5</pFieldIndex>'),
  );
  test(
    'full type',
    proc('blue.noteProcessor.MultiplyProcessor', '<pFieldIndex>4</pFieldIndex><value>0.5</value>'),
  );
  for (const [name, xml] of [
    ['conflict', short.replace('<value>', '<pfield>4</pfield><value>')],
    ['duplicate alias', short.replace('<value>', '<pFieldIndex>5</pFieldIndex><value>')],
    ['wrong case', short.replaceAll('pFieldIndex', 'pfieldIndex')],
    ['unknown namespace', short.replace('AddProcessor', 'vendor.AddProcessor')],
    ['not a registered processor', proc('Code')],
    ['not a field alias', short.replace('AddProcessor', 'PchAddProcessor')],
    ['empty', short.replace('+005', '')],
    ['overflow', short.replace('+005', '2147483648')],
    ['fraction', short.replace('+005', '4.0')],
    [
      'malformed value precedes conflict',
      short.replace('<value>1.0', '<pfield>4</pfield><value>bad'),
    ],
  ])
    test(name, xml, true);
  const direct = `<noteProcessorChain name=" x ">${short}</noteProcessorChain>`;
  const wrapped = `<npc name=" x "><noteProcessorChain>${full}</noteProcessorChain></npc>`;
  const preset = (name, entries, reject = false) =>
    add(
      'processor preset alias ' + name,
      replace(
        canonical,
        '<noteProcessorChainMap/>',
        `<noteProcessorChainMap>${entries}</noteProcessorChainMap>`,
      ),
      { reject },
    );
  preset('direct first', direct + '<noteProcessorChain name="x"/>' + wrapped);
  preset('wrapped first', wrapped + direct);
  preset(
    'short types',
    '<noteProcessorChain name="short">' +
      ['Retrograde', 'Rotate', 'SubList', 'Inversion', 'Equals', 'PchAdd', 'PchInversion']
        .map((kind) => proc(kind + 'Processor'))
        .join('') +
      '</noteProcessorChain>',
  );
  for (const [name, xml] of [
    ['same direct', direct + direct],
    ['same wrapped', wrapped + wrapped],
    ['three entries', wrapped + direct + wrapped],
    ['different payload', direct + wrapped.replace('<value>1', '<value>2')],
    ['missing chain', '<npc name="x"/>'],
    ['empty name', '<noteProcessorChain name=" "/>'],
    ['unknown attribute', '<noteProcessorChain name="x" unknown="keep"/>'],
    ['unknown child', '<noteProcessorChain name="x"><future/></noteProcessorChain>'],
    ['invalid nested field', direct.replace('+005', '0')],
  ])
    preset(name, xml, true);
}
