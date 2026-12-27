import {
  bankResources,
  duplicateWidgets,
  repairedWidgetXml,
  widgetResources,
} from './widgets7.mjs';
import { jmaskResources } from './jmask.mjs';
import { objectResources } from './objects7.mjs';
import { unitResources } from './unit.mjs';
import { payloadResources } from './payload.mjs';
import { polyResources } from './poly.mjs';
import { historicalResources } from './historical.mjs';
import { rhinoResources, electronScriptXml } from './legacy-scripts.mjs';
import { writerCases, writerResources, verifyWriterResource } from './save-stability.mjs';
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
const nestedLibrarySynth =
  '<instrument type="blue.orchestra.BlueSynthBuilder" editEnabled="false">' +
  '<name>Nested Synth</name>' +
  '<comment>Structured library fixture</comment>' +
  '<instrumentText>aTone VoiceTone &lt;freq&gt;, &lt;mult&gt;, &lt;amp&gt;\nouts aTone, aTone</instrumentText>' +
  '<graphicInterface editEnabled="false">' +
  '<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">' +
  '<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="lib-outer-group">' +
  '<x>12</x><y>12</y><groupName>Voice</groupName><height>120</height><width>260</width>' +
  '<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="lib-inner-group">' +
  '<x>10</x><y>10</y><groupName>Controls</groupName><height>96</height><width>236</width>' +
  '<bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="lib-freq-knob">' +
  '<objectName>freq</objectName><x>10</x><y>10</y><minimum>200</minimum><maximum>1000</maximum><value>440</value>' +
  '<label>Freq</label><labelEnabled>true</labelEnabled><knobWidth>60</knobWidth>' +
  '<valueDisplayEnabled>true</valueDisplayEnabled><automationAllowed>true</automationAllowed>' +
  '</bsbObject>' +
  '<bsbObject type="blue.orchestra.blueSynthBuilder.BSBDropdown" version="2" uniqueId="lib-mult-dd">' +
  '<objectName>mult</objectName><x>82</x><y>18</y><selectedIndex>0</selectedIndex><automationAllowed>false</automationAllowed>' +
  '<bsbDropdownItemList>' +
  '<bsbDropdownItem uniqueId="opt-unison"><name>Unison</name><value>1</value></bsbDropdownItem>' +
  '<bsbDropdownItem uniqueId="opt-fifth"><name>Fifth</name><value>1.5</value></bsbDropdownItem>' +
  '</bsbDropdownItemList>' +
  '</bsbObject>' +
  '<bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="lib-amp-knob">' +
  '<objectName>amp</objectName><x>162</x><y>10</y><minimum>0</minimum><maximum>0.5</maximum><value>0.12</value>' +
  '<label>Amp</label><labelEnabled>true</labelEnabled><knobWidth>60</knobWidth>' +
  '<valueDisplayEnabled>true</valueDisplayEnabled><automationAllowed>true</automationAllowed>' +
  '</bsbObject>' +
  '</bsbObject>' +
  '</bsbObject>' +
  '</bsbObject>' +
  '</graphicInterface>' +
  '<parameterList>' +
  '<parameter name="freq" uniqueId="lib-param-freq" min="200" max="1000" value="440" bdresolution="-1" automationEnabled="false"/>' +
  '<parameter name="amp" uniqueId="lib-param-amp" min="0" max="0.5" value="0.12" bdresolution="-1" automationEnabled="false"/>' +
  '</parameterList>' +
  '<presetGroup name="Presets">' +
  '<presetGroup name="Tones">' +
  '<preset name="Base" uniqueId="preset-base">' +
  '<setting name="freq">ver2:440</setting>' +
  '<setting name="mult">id:opt-unison</setting>' +
  '<setting name="amp">ver2:0.12</setting>' +
  '</preset>' +
  '<preset name="High" uniqueId="preset-high">' +
  '<setting name="freq">ver2:300</setting>' +
  '<setting name="mult">id:opt-fifth</setting>' +
  '<setting name="amp">ver2:0.16</setting>' +
  '</preset>' +
  '</presetGroup>' +
  '</presetGroup>' +
  '<opcodeList>' +
  '<udo><style>CLASSIC</style><opcodeName>VoiceTone</opcodeName><outTypes>a</outTypes><inTypes>kik</inTypes>' +
  '<codeBody>kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult\nxout aSig</codeBody>' +
  '<comments>Local voice oscillator</comments></udo>' +
  '</opcodeList>' +
  '</instrument>';
function editedLibrarySynths() {
  const loaded = readResourceXml('instrument', nestedLibrarySynth, {
    kind: 'library',
    label: 'Nested Synth',
  });
  assert.ok(loaded.ok, JSON.stringify(loaded.diagnostics));
  const voice = loaded.value;
  assert.equal(voice.updateWidgetValue('freq', 660), true);
  const knob = voice.saveAsXML().toXml();
  assert.match(knob, /<value>660<\/value>/);
  assert.match(knob, /<parameter [^>]*name="freq"[^>]*value="660\.0"/);
  assert.ok(knob.includes('<setting name="freq">ver2:440</setting>'));
  const opcode = voice.getOpcodeList().getOpcode(0);
  opcode.setCode('kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult * 2\nxout aSig');
  opcode.setComments('Octave');
  return [
    ['instrument', knob],
    ['instrument', voice.saveAsXML().toXml()],
  ];
}
const inputs = [
  ['instrument', instrument],
  ['instrument', nestedLibrarySynth],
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
  ...payloadResources,
  ...polyResources,
  ...unitResources,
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
  ...rhinoResources,
  ...writerResources,
  ...editedLibrarySynths(),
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
    const legacy = rhinoResources.some(([, fixture]) => fixture === xml);
    if (legacy) {
      const raw = reference(source, xml);
      assert.equal(raw.ok, false);
      assert.equal(raw.diagnostics[0].code, 'type');
    }
    const value = reference(source, legacy ? electronScriptXml(xml) : xml);
    assert.equal(value.ok, !reject, label + ' ' + JSON.stringify(value.diagnostics));
    if (value.ok && !writerCases.has(xml)) {
      const reopen = reference(source, value.xml);
      for (const d of reopen.diagnostics)
        assert.ok(['P-TIME-STATE-HISTORICAL-RULER', 'SL-H06', 'BSB-LINE-ORDER'].includes(d.code));
      assert.deepEqual(
        reopen,
        { ...value, diagnostics: reopen.diagnostics },
        label + ' stable reference',
      );
      value.reopen = reopen.diagnostics;
      if (duplicateWidgets.has(xml))
        value.xml = repairedWidgetXml(value.xml, value.diagnostics, 'VSlider');
    }
    resources.push({ source, xml });
    expected.push(value);
  }
  function verifyResources(host, results) {
    assert.equal(results.length, resources.length);
    for (const [i, actual] of results.entries()) {
      const { source, xml } = resources[i];
      if (writerCases.has(xml)) {
        verifyWriterResource(xml, expected[i], (text) => reference(source, text), actual);
        continue;
      }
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
