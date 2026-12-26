import { embeddedCsd, retainedObjects } from './retained-objects.mjs';

// Exercise only XML, edits and reload. Never invoke authored score generators.
export function objectCases({ add, canonical, replace }) {
  for (const [name, xml, reject = false] of retainedObjects) {
    add('retained ' + name, replace(canonical, '</soundLayer>', xml + '</soundLayer>'), {
      compile: null,
      reject,
    });
  }
  const definition = embeddedCsd.replace('<soundObject ', '<soundObject objRefId="doc" ');
  const shared = replace(
    canonical,
    '<soundObjectLibrary/>',
    '<soundObjectLibrary>' + definition + '</soundObjectLibrary>',
  );
  const instance =
    '<soundObject type="Instance"><soundObjectReference soundObjectLibraryID="doc"/></soundObject>';
  add(
    'retained CSD shared references',
    replace(shared, '</soundLayer>', instance.repeat(2) + '</soundLayer>'),
    {
      compile: null,
    },
  );
  add('retained CSD malformed definition', replace(shared, '</csdText>', '</csdText><csdText/>'), {
    compile: null,
    reject: true,
  });
  const target = '<soundObject type="ZakLineObject"><zakSpace>2</zakSpace></soundObject>';
  const frozenInstance =
    '<soundObject type="FrozenSoundObject"><soundObject type="Instance"><soundObjectReference soundObjectLibraryID="0"/></soundObject></soundObject>';
  const library = replace(
    canonical,
    '<soundObjectLibrary/>',
    '<soundObjectLibrary>' + target + '</soundObjectLibrary>',
  );
  add(
    'retained Frozen library reference',
    replace(library, '</soundLayer>', frozenInstance + '</soundLayer>'),
    { compile: null },
  );
  const live = library.replace(
    '<bin>\n        <null/>',
    '<bin>\n        <liveObject uniqueId="cell">' + frozenInstance + '</liveObject>',
  );
  if (live === library) throw new Error('Missing Blue Live grid cell');
  add('retained Frozen Blue Live reference', live, { compile: null });
  const clip = (item) =>
    replace(
      library,
      '  </score>',
      '<trackLayerGroup name="Rows" uniqueId="g"><tracks><track uniqueId="a"/><track uniqueId="b"/></tracks></trackLayerGroup></score>' +
        '<clips version="1"><scene id="s" name="Verse" color="#AB1234"><clip groupId="g" trackId="a" id="c" mode="loop">' +
        item +
        '</clip></scene></clips>',
    );
  add('retained Frozen clip reference', clip(frozenInstance), { compile: null });
  add('retained Frozen unbound clip reference', clip(frozenInstance.replace('"0"', '"null"')), {
    compile: null,
    reject: true,
  });
  const fixture = (name, kind, body, reject = false, attrs = '') => {
    const object = `<soundObject type="blue.soundObject.${kind}"${attrs}>${body}</soundObject>`;
    add('objects7 ' + name, replace(canonical, '</soundLayer>', object + '</soundLayer>'), {
      compile: null,
      reject,
    });
  };
  fixture('empty sound', 'Sound', '');
  fixture(
    'builder script',
    'ObjectBuilder',
    '<languageType> JAVASCRIPT </languageType><code>  text  </code>',
  );
  fixture(
    'builder invalid language',
    'ObjectBuilder',
    '<languageType>UNSUPPORTED</languageType>',
    true,
  );
  fixture(
    'sound wrong template',
    'Sound',
    '<instrument type="blue.orchestra.GenericInstrument"/>',
    true,
  );
  const line =
    '<line name="gain" version="2" max="2" min="-1" resolution="-1"><linePoint x="0" y="1"/></line>';
  fixture('line points', 'LineObject', line);
  fixture('duplicate line', 'LineObject', line + line, true);
  fixture(
    'sound text',
    'Sound',
    '<instrumentText>  body &amp; text\n </instrumentText><comment> old </comment>',
  );
  fixture(
    'sound template',
    'Sound',
    '<instrument type="blue.orchestra.BlueSynthBuilder"><name>Voice</name></instrument>',
  );
  fixture(
    'sound conflict',
    'Sound',
    '<instrumentText>old</instrumentText><instrument type="blue.orchestra.BlueSynthBuilder"><name>other</name></instrument>',
    true,
  );
  fixture(
    'builder',
    'ObjectBuilder',
    '<code>  code\n </code><comment> text </comment><isExternal>true</isExternal><commandLine> command </commandLine><graphicInterface/>',
    false,
    ' editEnabled="false"',
  );
  fixture(
    'builder language conflict',
    'ObjectBuilder',
    '<languageType>PYTHON</languageType><isExternal>true</isExternal>',
    true,
  );
  const grid =
    '<steps>1</steps><track><columns><track><type>2</type></track></columns><trackerNotes><trackerNote><tied>true</tied><otherField val="64"/></trackerNote></trackerNotes></track>';
  fixture(
    'tracker',
    'TrackerObject',
    '<stepsPerBeat>4</stepsPerBeat><tracks>' + grid + '</tracks>',
  );
  fixture(
    'tracker duration and surplus',
    'TrackerObject',
    '<duration>4.5</duration><trackList>' +
      grid.replace('</trackerNote>', '<field val="  extra "/></trackerNote>') +
      '</trackList>',
  );
  for (const [kind, token] of [
    [0, '8'],
    [1, '8.01'],
    [2, '128'],
    [4, '5'],
  ]) {
    const numeric = kind === 4 ? '<usingRange>true</usingRange><rangeMax>4</rangeMax>' : '';
    const invalid = grid
      .replace('<type>2</type>', '<type>' + kind + '</type>' + numeric)
      .replace('val="64"', 'val="' + token + '"');
    fixture(
      'tracker invalid cell ' + kind,
      'TrackerObject',
      '<trackList>' + invalid + '</trackList>',
      true,
    );
  }
  fixture(
    'tracker invalid steps',
    'TrackerObject',
    '<trackList>' + grid.replace('1</steps>', '2</steps>') + '</trackList>',
    true,
  );
  fixture(
    'tracker conflicting grids',
    'TrackerObject',
    '<tracks/><trackList><steps>2</steps></trackList>',
    true,
  );
}

// Standalone loader coverage for each origin, independent of project migrations.
const historicalObjects = [
  ['LineObject', '<line min="0" max="1"><linePoint x="0" y="0.5"/></line>'],
  ['Sound', '<instrumentText>  voice  </instrumentText>'],
  ['ObjectBuilder', '<syntaxType>Python</syntaxType><code>  score  </code>'],
  ['TrackerObject', '<tracks><steps>0</steps><track/></tracks>'],
  ['TrackerObject', '<stepsPerBeat>0</stepsPerBeat>', true],
  ['ObjectBuilder', '<syntaxType>unknown</syntaxType>', true],
].map(([kind, body, reject]) => [
  'soundObject',
  `<soundObject type="blue.soundObject.${kind}">${body}</soundObject>`,
  reject,
]);

export const objectResources = [
  ...historicalObjects,
  ...['-1', 'NOT_SUPPORTED'].flatMap((mode) => {
    const timing = `<timeBehavior>${mode}</timeBehavior><repeatPoint type="FRAME"><frameCount>240</frameCount></repeatPoint>`;
    const machine =
      '<outputMode>AUDIO</outputMode><instrument type="blue.orchestra.BlueSynthBuilder"/>' +
      '<scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText/><commandLine/></scoreGeneration><comment/>';
    return [
      [
        'soundObject',
        `<soundObject type="Sound">${timing}<instrumentText>voice</instrumentText></soundObject>`,
      ],
      ['soundObject', `<soundObject type="Machine">${timing}${machine}</soundObject>`],
    ];
  }),
  ...retainedObjects.map(([, xml, reject]) => ['soundObject', xml, reject]),
];
