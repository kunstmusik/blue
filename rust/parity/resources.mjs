import { bankResources, widgetResources } from './widgets7.mjs';
import { jmaskResources } from './jmask.mjs';
import { objectResources } from './objects7.mjs';
import { historicalResources } from './historical.mjs';
import { selectResources } from './selection.mjs';
// Resource entry points accept one item at a time. Provenance never selects
// a more permissive parser, even with a resource from an older library.
import assert from 'node:assert/strict';
import { referenceRequire } from './reference-build.mjs';
import { builder, controls, preset, modern, classic, oldEffect } from './project4.mjs';
const { readResourceXml } = referenceRequire('index.js');

const instrument =
  '<instrument type="blue.orchestra.GenericInstrument"><name>My Voice</name><instrumentText> a1 Gain a2, .4\n</instrumentText><opcodeList>' +
  classic +
  '</opcodeList></instrument>';
const phrase =
  '<soundObject type="blue.soundObject.GenericScore"><name>Scale</name><scoreText> i1 0 2 550 0.25 </scoreText></soundObject>';
const inputs = [
  ['instrument', instrument],
  [
    'instrument',
    builder(
      controls,
      'a1 oscili &lt;gain&gt;, 440',
      '<bsbParameterList/>' + preset + '<opcodeList>' + modern + '</opcodeList>',
    ),
  ],
  ['instrument', builder('', '', '<bsbParameterList/><parameterList/>'), true],
  ['instrument', instrument.replace('<name>', '<unknown/><name>'), true],
  ['effect', oldEffect],
  [
    'effect',
    oldEffect
      .replace('<name>', '<style>MODERN</style><name>')
      .replace('<bsbParameterList/>', '<opcodeList>' + modern + '</opcodeList>'),
  ],
  ['effect', oldEffect.replace('<name>', '<hidden/><name>'), true],
  ['soundObject', phrase],
  ['soundObject', phrase.replace('</soundObject>', '<score>conflict</score></soundObject>'), true],
  ['udo', classic],
  ['udo', modern],
  ['udo', modern.replace('<inputArguments>', '<inTypes/><inputArguments>')],
  ['udo', '<udo><style>MODERN</style><outTypes>0</outTypes><codeBody>print 1</codeBody></udo>'],
  ['udo', '<udo><inTypes>a</inTypes><inputArguments>v:a</inputArguments></udo>', true],
  ['udo', '<instrument/>', true],
  ['preset', preset],
  ['preset', '<preset uniqueId="p1"><setting name="x"> &lt;&amp;&gt; </setting></preset>'],
  ['preset', preset.replace('id2', 'id1'), true],
  [
    'preset',
    preset.replace('currentPresetUniqueId="id1"', 'currentPresetUniqueId="missing"'),
    true,
  ],
  ['preset', preset.replace('name="z"', 'name="a"'), true],
  ['preset', '<udo/>', true],
  ...historicalResources,
  ...objectResources,
  ...widgetResources,
  [
    'soundObject',
    phrase.replace(
      '<scoreText>',
      '<noteProcessorChain><noteProcessor type="blue.noteProcessor.TuningProcessor"><scale>media/temperament.scl</scale></noteProcessor><noteProcessor type="blue.noteProcessor.PythonProcessor"><code>  # never execute  </code></noteProcessor><noteProcessor type="blue.noteProcessor.SwitchProcessor"><pfield1>4</pfield1><pfield2>5</pfield2></noteProcessor></noteProcessorChain><scoreText>',
    ),
  ],
  [
    'soundObject',
    phrase.replace(
      '<scoreText>',
      '<noteProcessorChain><noteProcessor type="blue.noteProcessor.SwitchProcessor"><pfield1>0</pfield1></noteProcessor></noteProcessorChain><scoreText>',
    ),
    true,
  ],
  ...bankResources,
  ...jmaskResources,
];

export function resourceSuite(matches) {
  const resources = [];
  const expected = [];
  function reference(source, xml) {
    const { kind, origin, label } = source;
    const result = readResourceXml(kind, xml, {
      kind: origin === 'library' ? 'library' : kind,
      label,
    });
    const out = { ok: result.ok, diagnostics: result.diagnostics };
    if (result.ok) {
      out.xml = result.value.saveAsXML().toXml();
      if (kind === 'udo') out.opcodeCsd = result.value.toCSD();
    }
    return out;
  }
  for (const { source, xml, reject } of selectResources(inputs, matches)) {
    const { label } = source;
    const value = reference(source, xml);
    assert.equal(value.ok, !reject, label + ' ' + JSON.stringify(value.diagnostics));
    if (value.ok) {
      const reopen = reference(source, value.xml);
      for (const d of reopen.diagnostics)
        assert.ok(['P-TIME-STATE-HISTORICAL-RULER', 'SL-H06'].includes(d.code));
      assert.deepEqual(
        reopen,
        { ...value, diagnostics: reopen.diagnostics },
        label + ' stable reference',
      );
      value.reopen = reopen.diagnostics;
    }
    resources.push({ source, xml });
    expected.push(value);
  }
  function verifyResources(host, results) {
    assert.equal(results.length, resources.length);
    for (const [i, actual] of results.entries()) {
      const { source } = resources[i];
      assert.deepEqual(actual, expected[i], host + ' ' + source.label);
      if (actual.ok) {
        const { reopen, ...loaded } = actual;
        assert.deepEqual(
          reference(source, actual.xml),
          { ...loaded, diagnostics: reopen },
          host + ' cross-read ' + source.label,
        );
      }
    }
    console.log(host + ' passed ' + results.length + ' standalone resource cases');
  }
  return { resources, verifyResources };
}
