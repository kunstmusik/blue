// Synthetic inert data using Java's pre-32454df6 writer fields. Neither
// the old nor the normalized script is evaluated during this comparison.
import assert from 'node:assert/strict';

const instrument =
  '<instrument type="blue.orchestra.RhinoInstrument"><name>Historical instrument</name><instrumentText>  // left &amp; right\n\t</instrumentText></instrument>';
const object =
  '<soundObject type="blue.soundObject.RhinoObject" onLoadProcessable="true"><name>Historical object</name><timeBehavior>2</timeBehavior><startTime>0</startTime><subjectiveDuration>1</subjectiveDuration><javaScriptCode>  // note &lt;old&gt;\n\t</javaScriptCode></soundObject>';

export const rhinoResources = [
  ['instrument', instrument],
  ['soundObject', object],
];

// The Electron reader rejects these two Java classes. Compare with the
// same fields under their recognized name and cross-read actual Rust output.
export function electronScriptXml(xml) {
  return xml
    .replace('type="blue.orchestra.RhinoInstrument"', 'type="blue.orchestra.JavaScriptInstrument"')
    .replace('type="blue.soundObject.RhinoObject"', 'type="blue.soundObject.JavaScriptObject"');
}

export async function checkRhinoClasses({ page, rust, inspect, readProjectXml }) {
  const arrangement =
    '<arrangement><instrumentAssignment arrangementId="1" isEnabled="true">' +
    instrument +
    '</instrumentAssignment></arrangement>';
  const library =
    '<soundObjectLibrary>' +
    object.replace(' onLoadProcessable="true"', ' onLoadProcessable="true" objRefId="origin"') +
    '</soundObjectLibrary>';
  const initial = '<blueData version="2.9.2">' + arrangement + library + '</blueData>';
  // Default mixer parameter IDs are allocated independently by each reader.
  // Compare the modern fixture against Electron, then require byte equality
  // between Rust's legacy and modern reads with the same allocator seed.
  let expected;
  await inspect(electronScriptXml(initial), page, false, (saved) => {
    expected = saved;
  });
  for (const raw of [
    initial,
    initial.replace(instrument, electronScriptXml(instrument)),
    initial.replace(library, electronScriptXml(library)),
  ]) {
    const ts = readProjectXml(raw);
    assert.equal(ts.ok, false);
    assert.equal(ts.diagnostics[0].code, 'type');
    const { report, saved } = await rust(raw, undefined, page, false, expected);
    assert.ok(report.ok && !saved.includes('Rhino'));
    assert.ok(saved.includes('<instrumentText>  // left &amp; right\n\t</instrumentText>'));
    assert.ok(saved.includes('<javaScriptCode>  // note &lt;old&gt;\n\t</javaScriptCode>'));
    assert.ok(saved.includes('onLoadProcessable="true"'));
    const reload = readProjectXml(saved);
    assert.ok(reload.ok && reload.value.saveToString() === saved);
  }
  const voice = '/blueData/arrangement[1]/instrumentAssignment[1]/instrument[1]';
  const item = '/blueData/soundObjectLibrary[1]/soundObject[1]';
  const invalid = [];
  for (const [bad, path] of [
    [initial.replace('blue.orchestra.RhinoInstrument', 'RhinoInstrument'), voice + '/@type'],
    [initial.replace('blue.soundObject.RhinoObject', 'RhinoObject'), item + '/@type'],
    [initial.replace('blue.soundObject.RhinoObject', 'other.RhinoObject'), item + '/@type'],
    [initial.replace('</instrument>', '<unsupported/></instrument>'), voice + '/unsupported[1]'],
    [
      initial.replace('</soundObject>', '<javaScriptCode/></soundObject>'),
      item + '/javaScriptCode[2]',
    ],
  ]) {
    const { report } = await rust(bad, undefined, page);
    assert.equal(report.ok, false);
    assert.equal(report.diagnostics.find((d) => d.severity === 'error')?.path, path);
    invalid.push(bad);
  }
  console.log('Historical Java script classes: 3 accepted, 5 rejected');
  return { initial, invalid };
}
