// The same inputs pass through the live Electron reader, native Rust and both
// WASM bindings. Pin decisions independently so a change in both readers shows.
import assert from 'node:assert/strict';

const orchestra =
  '<globalOrcSco><globalOrc>;before\n0dbfs = 0.5 ; old\n;after\n</globalOrc></globalOrcSco>';
const group =
  '<soundObject type="blue.soundObject.PolyObject"><name>Group</name><pixelSecond>50</pixelSecond></soundObject>';
const pattern =
  '<score><patternsLayerGroup><patternLayer name="First" solo="true"><patternData>0101</patternData></patternLayer></patternsLayerGroup></score>';
const conflict =
  group.replace('PolyObject', 'GenericScore') + orchestra.replace('; old', '\n0dbfs = 1');
const rows = [
  { versions: [null, '2', '2.1', '2.1.9', '2.1.10_beta', '2.1.10_dev'], lift: true, wrap: true },
  { versions: ['2.1.10', '2.1.11', '2.2.9', '2.3.0_beta1', '2.3.0_dev'], wrap: true },
  {
    versions: [
      '2.3',
      '2.3.0',
      '2.3.1',
      '2.7.4_dev',
      '2.10.1',
      '4294967295.0.0',
      '2.4294967295.0',
      '2.3.4294967295',
    ],
  },
  {
    versions: [
      '',
      ' ',
      '2..3',
      '2.3.0.1',
      '2.7.4_dev1',
      '2.7.4_preview',
      '-2.3.0',
      '+2.3.0',
      ' 2.3.0',
      '2.3.0 ',
    ],
    invalid: true,
  },
  // Electron accepts the token. Rust rejects components outside u32.
  { versions: ['4294967296.0.0', '2.4294967296.0', '2.3.4294967296'], overflow: true },
];

const invalidVersion = ['value', '/blueData/@version'];
const currentRoot = ['member', '/blueData/soundObject[1]'];
const directPattern = ['member', '/blueData/score[1]/patternsLayerGroup[1]/patternLayer[1]'];

function expectFailure(report, expected, label) {
  assert.equal(report.ok, false, label);
  const error = report.diagnostics.find((issue) => issue.severity === 'error');
  assert.deepEqual([error?.code, error?.path], expected, label);
}

export async function checkProjectVersions({ page, inspect, rust, readProjectXml }) {
  const invalidInputs = [];
  let accepted = 0;
  for (const { versions, lift, wrap, invalid, overflow } of rows) {
    const firstError = lift
      ? ['conflict', '/blueData/globalOrcSco[1]/globalOrc[1]']
      : wrap
        ? ['type', '/blueData/soundObject[1]/@type']
        : currentRoot;
    for (const version of versions) {
      for (const [body, failure] of [
        [orchestra + group, !wrap && currentRoot],
        [group + orchestra, !wrap && currentRoot],
        [orchestra, false],
        [pattern, !wrap && directPattern],
        [conflict, firstError],
      ]) {
        const attr = version === null ? '' : ` version="${version}"`;
        const xml = `<blueData${attr}>${body}</blueData>`;
        if (invalid || overflow || failure) {
          const reference = readProjectXml(xml);
          if (invalid || failure) expectFailure(reference, invalid ? invalidVersion : failure, xml);
          else assert.equal(reference.ok, true, xml);
          const { report } = await rust(xml, undefined, page);
          expectFailure(report, invalid || overflow ? invalidVersion : failure, xml);
          invalidInputs.push(xml);
          continue;
        }
        const { original, canonical } = await inspect(xml, page, false, (saved) => {
          assert.ok(saved.startsWith('<blueData version="2.10.1">'), xml);
          if (body.includes(orchestra)) {
            assert.equal(saved.includes('0dbfs = 0.5 ; old'), !lift, xml);
            if (lift) assert.ok(saved.includes('<diskZeroDbFS>0.5</diskZeroDbFS>'), xml);
          }
          if (body.includes(group))
            assert.ok(saved.includes('<zoomIterations>-32</zoomIterations>'), xml);
          if (body === pattern)
            assert.ok(saved.includes('<patternData>0101000000000000</patternData>'), xml);
        });
        assert.ok(original.ok && canonical.ok, xml);
        accepted++;
      }
    }
  }
  assert.equal(accepted, 52);
  assert.equal(invalidInputs.length, 108);
  console.log(
    'Project version boundaries:',
    accepted,
    'accepted,',
    invalidInputs.length,
    'rejected',
  );
  // Pin the distinction between the historical and residual-root checks.
  for (const [version, member] of [
    ['2.3.0_beta1', undefined],
    ['2.3.0', 'soundObject'],
  ]) {
    const root = `<blueData version="${version}">${group}<score/></blueData>`;
    for (const report of [readProjectXml(root), (await rust(root, undefined, page)).report]) {
      expectFailure(report, ['conflict', '/blueData/soundObject[1]'], root);
      assert.equal(report.diagnostics[0].member, member);
    }
    // Both reject this corrupt file. Rust has always checked duplicate
    // contexts first. Electron checks the beta container first during upgrade.
    const duplicate = `<blueData version="${version}"><score><timeContext/><timeContext/><patternsLayerGroup><patternLayers/><patternLayers/><patternLayer/></patternsLayerGroup></score></blueData>`;
    const contextPath = '/blueData/score[1]/timeContext[2]';
    const tsPath =
      member === undefined
        ? '/blueData/score[1]/patternsLayerGroup[1]/patternLayers[2]'
        : contextPath;
    expectFailure(readProjectXml(duplicate), ['cardinality', tsPath], duplicate);
    expectFailure(
      (await rust(duplicate, undefined, page)).report,
      ['cardinality', contextPath],
      duplicate,
    );
    invalidInputs.push(root, duplicate);
  }
  invalidInputs.push(...(await checkTimeBoundaries({ page, inspect, rust, readProjectXml })));
  return { initial: `<blueData>${group}${orchestra}</blueData>`, invalid: invalidInputs };
}

const markers =
  '<markersList>' +
  '<marker name="A"><time type="BBT"><bar>4294967295</bar><beat>2</beat><ticks>959</ticks></time></marker>' +
  '<marker name="A"><time type="BBST"><bar>1</bar><beat>1</beat><sixteenth>4</sixteenth><ticks>239</ticks></time></marker>' +
  '<marker name="A"><time type="FRAME"><frameNumber>9007199254740991</frameNumber></time></marker>' +
  '</markersList>';

async function checkTimeBoundaries({ page, inspect, rust, readProjectXml }) {
  const invalid = [];
  async function reject(xml, expected, rustOnly = false) {
    const reference = readProjectXml(xml);
    if (rustOnly) assert.ok(reference.ok, xml);
    else expectFailure(reference, expected, xml);
    expectFailure((await rust(xml, undefined, page)).report, expected, xml);
    invalid.push(xml);
  }

  for (const owner of ['/blueData', '/blueData/score[1]']) {
    const path = owner + '/timeContext[1]/ppq';
    const project = (ppq) => {
      const context = `<timeContext>${ppq}</timeContext>`;
      return owner === '/blueData'
        ? `<blueData>${context}${markers}<score/></blueData>`
        : `<blueData>${markers}<score>${context}</score></blueData>`;
    };
    const ppq = '<ppq>960</ppq>';
    const { typescript, original, canonical } = await inspect(
      project(ppq),
      page,
      false,
      (saved) => {
        assert.ok(!saved.includes('<ppq>'), owner);
        assert.ok(saved.replace(/>\s+</g, '><').includes(markers), owner);
      },
    );
    assert.ok(original.ok && canonical.ok, owner);
    for (const diagnostics of [typescript, original.diagnostics]) {
      assert.deepEqual(
        diagnostics.map(({ severity, code, path }) => [severity, code, path]),
        [['warning', 'P-PPQ', path + '[1]']],
      );
    }
    assert.deepEqual(canonical.diagnostics, []);
    await reject(project(ppq + ppq), ['cardinality', path + '[2]']);
    for (const value of ['480', '960.5']) {
      await reject(project(`<ppq>${value}</ppq>`), ['value', path + '[1]']);
    }
  }

  const xml = `<blueData>${markers}<score/></blueData>`;
  await reject(xml.replace('9007199254740991', '9007199254740992'), [
    'value',
    '/blueData/markersList[1]/marker[3]/time[1]/frameNumber[1]',
  ]);
  await reject(xml.replace('<sixteenth>4', '<sixteenth>5'), [
    'value',
    '/blueData/markersList[1]/marker[2]/time[1]/sixteenth[1]',
  ]);
  // Electron accepts this bar, but Rust must not truncate it to fit u32.
  await reject(
    xml.replace('4294967295', '4294967296'),
    ['unsupported', '/blueData/markersList[1]/marker[1]/time[1]/bar[1]'],
    true,
  );
  return invalid;
}
