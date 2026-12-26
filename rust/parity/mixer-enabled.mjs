import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';

// eb38945f1 and 9a56ed36af wrote an attribute. Current Electron rejects
// that attribute, so compare the migration with the equivalent child form.
export async function inspectMixerEnabled({ page, rust, readProjectXml, Project }) {
  const tracks = readFileSync(
    new URL('../fixtures/mixer-track-audio.blue', import.meta.url),
    'utf8',
  );
  const wrap = (attr, body) => `<blueData><mixer enabled="${attr}">${body}</mixer></blueData>`;
  const child = (value) => `<enabled>${value}</enabled>`;
  // Default Master from the 9a56ed36af Channel and Parameter writers,
  // with a deterministic ID. The two fields had different units.
  const master = `<channel><name>Master</name><outChannel>Master</outChannel>
    <level>0</level><volume>1</volume><pan>0.5</pan><muted>false</muted><solo>false</solo>
    <effectsChain bin="pre"/><effectsChain bin="post"/>
    <parameter uniqueId="early-level" name="Volume" label="dB" min="-96.0" max="12.0"
      bdresolution="-1" automationEnabled="false" value="0.0">
      <line name="" version="2" max="12.0" min="-96.0" bdresolution="-1" color="-8355712"
        rightBound="false" endPointsLinked="false"/>
    </parameter></channel>`;
  const early = wrap('true', master);
  // A non-unity multiplier cannot be discarded or folded into an automated dB level.
  const automated = master
    .replace('<level>0</level>', '<level>-3</level>')
    .replace('automationEnabled="false" value="0.0"', 'automationEnabled="true" value="-3.0"')
    .replace(
      'endPointsLinked="false"/>',
      'endPointsLinked="false"><linePoint x="0" y="-3"/><linePoint x="1" y="-6"/></line>',
    );
  const fragment = readFileSync(
    new URL('../fixtures/mixer-volume-9a56ed36af.xml', import.meta.url),
    'utf8',
  );
  assert.equal(
    createHash('sha256').update(fragment).digest('hex'),
    'e864f15009b29ecf95bca819e278fa553466917ffcc895cfaa8a45e274f2a45f',
  );
  const historical =
    '<blueData><arrangement><instrumentAssignment arrangementId="1">' +
    '<instrument type="blue.orchestra.GenericInstrument"><name>Source</name></instrument>' +
    '</instrumentAssignment></arrangement>' +
    fragment +
    '</blueData>';
  const model = new Project();
  try {
    for (const value of ['true', 'false']) {
      const cases = [
        wrap(value, '<channels/><subChannels/>'),
        wrap(
          value,
          `<channelList list="channels"/><channelList list="subChannels"/>${master}<extraRenderTime>0</extraRenderTime>`,
        ),
        wrap(value, child(value)),
        wrap(value, automated),
        wrap(value, automated.replace('<volume>1</volume>', '<volume>0.5</volume>')),
        wrap(value, master.replace('<volume>1</volume>', '<volume>0.5</volume>')),
        historical.replace('enabled="true"', 'enabled="' + value + '"'),
        tracks.replace('<mixer ', `<mixer enabled="${value}" `).replace(child('true'), ''),
      ];
      for (const source of cases) {
        assert.equal(readProjectXml(source).ok, false);
        const current = source
          .replace(` enabled="${value}"`, '')
          .replace(child(value), '')
          .replace('<volume>1</volume>', '')
          .replaceAll('<volume>', '<legacyVolume>')
          .replaceAll('</volume>', '</legacyVolume>')
          .replace(/<mixer[^>]*>/, '$&' + child(value));
        const reference = readProjectXml(current);
        assert.ok(reference.ok, JSON.stringify(reference.diagnostics));
        await rust(current, reference.value.saveToString(), page);
        assert.ok(JSON.parse(model.loadXml(current, 'example', 'corpus')).ok);
        const canonical = model.saveXml();
        assert.match(canonical, new RegExp(`<mixer[^>]*>\\s*${child(value)}`));
        assert.doesNotMatch(canonical, /<mixer[^>]* enabled=/);
        if (source.includes('automationEnabled="true" value="-3.0"')) {
          assert.match(canonical, /<linePoint x="1.0" y="-6.0"/);
          assert.ok(canonical.includes('uniqueId="early-level"'));
        }
        if (source.includes('mono-track')) {
          assert.match(canonical, /association="mono-track"/);
          assert.match(canonical, /association="stereo-track"/);
        }
        const { report } = await rust(source, undefined, page, false, canonical);
        assert.ok(report.ok);
        if (source.includes('<volume>0.5</volume>')) {
          const volumes = report.diagnostics.filter((d) => d.code === 'P-MIXER-VOLUME');
          const values = source.includes('source-1') ? ['0.5', '0.75'] : ['0.5'];
          assert.deepEqual(volumes.map((d) => d.value).sort(), values);
          assert.ok(
            volumes.every((d) => d.severity === 'warning' && d.path.endsWith('/volume[1]')),
          );
          assert.deepEqual(
            [...canonical.matchAll(/<legacyVolume>([^<]+)</g)].map((m) => m[1]),
            values,
          );
          assert.doesNotMatch(canonical, /<volume>/);
          const copy = readProjectXml(canonical).value.historyCopy();
          assert.equal(copy.saveToString(), canonical);
        } else if (source.includes('early-level')) {
          assert.ok(report.diagnostics.some((d) => d.code === 'P-MIXER-UNITY'));
          assert.ok(canonical.includes('uniqueId="early-level"'));
          assert.doesNotMatch(canonical, /<volume>/);
        }
        const warnings = report.diagnostics.filter((d) => d.code === 'P-MIXER-ENABLED');
        assert.equal(warnings.length, 1);
        assert.equal(warnings[0].severity, 'warning');
        assert.equal(warnings[0].path, '/blueData/mixer[1]/@enabled');
        const reload = await rust(canonical, undefined, page);
        assert.ok(reload.report.ok);
        assert.ok(!reload.report.diagnostics.some((d) => d.code === 'P-MIXER-ENABLED'));
        assert.equal(readProjectXml(canonical).value.saveToString(), canonical);
      }
    }
  } finally {
    model.free();
  }
  const invalid = [
    early.replace('<volume>1</volume>', '<volume>0.5</volume><legacyVolume>2</legacyVolume>'),
    early.replace('<volume>1</volume>', '<volume>NaN</volume>'),
    early.replace('<level>0</level>', ''),
    early.replace(' enabled="true"', ''),
    early.replace('<volume>1</volume>', '<volume>1</volume><volume>1</volume>'),
  ];
  for (const xml of invalid) {
    const { report } = await rust(xml, undefined, page);
    assert.equal(report.ok, false);
    assert.match(report.diagnostics.at(-1).path, /channel\[1\]\/volume/);
  }
  for (const [xml, code, member] of [
    ...['', '0', '1', 'False', ' false '].map((raw) => [
      wrap(raw, child('false')),
      'value',
      '@enabled',
    ]),
    [wrap('true', child('false')), 'conflict', '@enabled'],
    [wrap('false', child('true')), 'conflict', '@enabled'],
    [wrap('true', child('oops')), 'value', 'enabled[1]'],
  ]) {
    const { report } = await rust(xml, undefined, page);
    assert.equal(report.ok, false);
    assert.equal(report.diagnostics.at(-1).code, code);
    assert.equal(report.diagnostics.at(-1).path, '/blueData/mixer[1]/' + member);
    invalid.push(xml);
  }
  // TS 0ecaf5ad3 serialized a different quantizer as child elements.
  // The current engines cannot infer an equivalent mode from these values.
  for (const [attribute, fields, member] of [
    [
      '',
      '<resolution>0.2</resolution><resolutionScale>1</resolutionScale><highPrecision>false</highPrecision>',
      'resolution',
    ],
    [
      ' bdresolution="0.25"',
      '<resolutionScale>1</resolutionScale><highPrecision>false</highPrecision>',
      'resolutionScale',
    ],
    [
      '',
      '<highPrecision>true</highPrecision><highPrecision>false</highPrecision>',
      'highPrecision',
    ],
  ]) {
    const xml =
      '<blueData><mixer><channel><name>Master</name>' +
      '<parameter name="Volume" curve="LINEAR" enabled="true"' +
      attribute +
      '>' +
      fields +
      '<points><point time="0" value="-1"/><point time="1" value="0"/></points>' +
      '</parameter></channel></mixer></blueData>';
    for (const report of [readProjectXml(xml), (await rust(xml, undefined, page)).report]) {
      assert.equal(report.ok, false);
      assert.equal(report.diagnostics.at(-1).code, 'member');
      assert.equal(
        report.diagnostics.at(-1).path,
        '/blueData/mixer[1]/channel[1]/parameter[1]/' + member + '[1]',
      );
    }
    invalid.push(xml);
  }
  return { initial: tracks, invalid };
}
