import assert from 'node:assert/strict';

// Exercise the two historical fixture families with real, selected mixer targets.

export function combinedCases(kind, fixture) {
  const volume = (id) =>
    `<parameter name="Volume" label="dB" uniqueId="${id}" min="-96" max="12" value="0" enabled="true"><points><point time="0" value="-12"/><point time="2" value="-3"/></points></parameter>`;
  const pan =
    kind === 'java'
      ? ''
      : '<parameter name="Pan" uniqueId="ts-param-1" value="0.5" enabled="true"><points><point time="0" value="0.25"/></points></parameter>';
  const mixer = fixture
    .match(/<mixer>[\s\S]*?<\/mixer>/)[0]
    .replace(
      '</channel>',
      volume(kind === 'java' ? 'java-param-1' : 'ts-param-2') + pan + '</channel>',
    );
  const group = fixture.match(/<audioLayerGroup [\s\S]*?<\/audioLayerGroup>/)[0];
  const shared =
    '<soundObjectLibrary><soundObject type="blue.soundObject.GenericScore"><name>Shared</name><score>i1 0 1 220</score></soundObject></soundObjectLibrary>';
  const instance =
    '<soundObject type="blue.soundObject.Instance"><soundObjectReference soundObjectLibraryID="0"/></soundObject>';
  const poly = `<soundObject type="blue.soundObject.PolyObject" name="Linked"><soundLayer>${instance}</soundLayer></soundObject>`;
  const context = '<timeContext><sampleRate>48000</sampleRate><ppq>960</ppq></timeContext>';
  const tempo =
    '<tempo><enabled>false</enabled><visible>true</visible><line min="60" max="180"><points>0,0.25 4,0.5</points></line></tempo>';
  const score = `<score panningEnabled="true" panLawDb="-6"><timeState><pixelSecond>128</pixelSecond></timeState>${group}${poly}</score>`;
  const live = `<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="held">${instance}</liveObject></bin></liveObjectBins></liveData>`;
  const parts = [
    '<projectProperties/>',
    '<globalOrcSco><globalOrc>; retain\n0dbfs=2\n</globalOrc></globalOrcSco>',
    context,
    tempo,
    shared,
    mixer,
    score,
    live,
  ];
  return [parts, parts.toReversed()].map(
    (sections) => `<blueData version="2.1.10_beta">${sections.join('')}</blueData>`,
  );
}

// Pin input facts independent of the two writers agreeing with each other.
export function assertCombinedSave(kind, saved, resolution) {
  const java = kind === 'java';
  const id = java ? 'java-param-1' : 'ts-param-2';
  const prefix = java ? 'java' : 'ts';
  assert.doesNotMatch(
    saved,
    /<(?:audioLayerGroup|audioLayers|audioLayer|points|ppq|pixelSecond)\b/,
  );
  assert.deepEqual(saved.match(/<sampleRate>.*?<\/sampleRate>/g), [
    '<sampleRate>48000</sampleRate>',
  ]);
  assert.ok(saved.includes('<globalOrc>; retain\n</globalOrc>'));
  for (const tag of ['zeroDbFS', 'diskZeroDbFS']) assert.ok(saved.includes(`<${tag}>2</${tag}>`));
  assert.ok(saved.includes('<useZeroDbFS>true</useZeroDbFS>'));
  assert.ok(saved.includes('<diskUseZeroDbFS>true</diskUseZeroDbFS>'));
  assert.match(saved, /<mixer panningEnabled="true" panLawDb="-6"/);
  assert.match(saved, /<timeState version="2">\s*<zoomIterations>11<\/zoomIterations>/);
  assert.deepEqual(
    Array.from(
      saved.matchAll(
        /<tempoPoint tempo="([^"]+)"[^>]*>\s*<timePosition[^>]*>\s*<csoundBeats>(\d+)/g,
      ),
      (m) => m.slice(1),
    ),
    [
      ['90', '0'],
      ['120', '4'],
    ],
  );
  assert.match(
    saved,
    /<soundObject type="blue.soundObject.GenericScore" objRefId="lib_0">[\s\S]*?<score>i1 0 1 220<\/score>/,
  );
  for (const section of ['liveData', 'score']) {
    const contents = saved.split(`</${section}>`).at(-2).split(`<${section}`).at(-1);
    assert.deepEqual(contents.match(/soundObjectLibraryID="[^"]+"/g), [
      'soundObjectLibraryID="lib_0"',
    ]);
  }
  assert.ok(saved.includes(`<channelList association="${prefix}-group-1"`));
  assert.ok(saved.includes(`uniqueId="${prefix}-group-1"`));
  const channel = saved
    .split(`<channel association="${prefix}-track-1">`)[1]
    .split('</channel>')[0];
  const volume = channel.split(`<parameter uniqueId="${id}"`)[1].split('</parameter>')[0];
  assert.match(volume, /name="Volume".*automationEnabled="true"/);
  if (resolution !== undefined) {
    assert.match(volume, /<line [^>]*version="2"/);
    const attribute = `bdresolution="${resolution}"`;
    assert.deepEqual(volume.match(/bdresolution="[^"]+"/g), [attribute, attribute]);
  }
  assert.deepEqual(volume.match(/<linePoint [^>]+>/g), [
    '<linePoint x="0.0" y="-12.0"/>',
    '<linePoint x="2.0" y="-3.0"/>',
  ]);
  if (!java) assert.match(channel, /uniqueId="ts-param-1" name="Pan".*automationEnabled="true"/);
  const track = saved
    .split(`uniqueId="${prefix}-track-1" automationSelectedIndex="${java ? 0 : 1}"`)[1]
    .split('</track>')[0];
  assert.deepEqual(
    Array.from(track.matchAll(/<parameterId>([^<]+)/g), (m) => m[1]),
    java ? [id] : ['ts-param-1', id],
  );
  assert.deepEqual(
    Array.from(track.matchAll(/<csoundBeats>([^<]+)/g), (m) => m[1]),
    java ? ['0', '4'] : ['1', '2'],
  );
  assert.ok(
    track.includes(
      java ? '<audioFile>/fixtures/wind.wav</audioFile>' : '<audioFile>fixtures/a.wav</audioFile>',
    ),
  );
}

export function combinedFailures(xml) {
  const target =
    xml.indexOf('<liveData>') < xml.indexOf('<score ')
      ? 'liveData[1]/liveObjectBins[1]/bin[1]/liveObject[1]'
      : 'score[1]/soundObject[1]/soundLayer[1]';
  const ref = target + '/soundObject[1]/soundObjectReference[1]';
  return [
    [
      '<projectProperties/>',
      '<projectProperties><sampleRate>96000</sampleRate></projectProperties>',
      'timeContext[1]/sampleRate[1]',
    ],
    ['>960<', '>240<', 'timeContext[1]/ppq[1]'],
    ['<points>0,0.25', '<points>bad,0.25', 'tempo[1]/line[1]/points[1]'],
    [
      'time="2" value="-3"',
      'time="2" value="oops"',
      'mixer[1]/channelListGroups[1]/channelList[1]/channel[1]/parameter[1]/points[1]/point[2]/@value',
    ],
    [
      'soundObjectLibraryID="0"',
      'soundObjectLibraryID="missing"',
      ref + '/@soundObjectLibraryID',
      ref,
    ],
    [
      '<fileStart>0',
      '<fileStart>bad',
      'score[1]/audioLayerGroup[1]/audioLayers[1]/audioLayer[1]/audioClip[1]/fileStart[1]',
    ],
    ['panLawDb="-6"', 'panLawDb="-9"', 'score[1]/@panLawDb'],
  ].map(([before, after, path, tsPath = path]) => [
    xml.replace(before, after),
    '/blueData/' + path,
    '/blueData/' + tsPath,
  ]);
}
