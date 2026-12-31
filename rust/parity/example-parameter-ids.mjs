import assert from 'node:assert/strict';

// The reviewed legacy examples have authored volume IDs but no panning IDs.
// Match the new IDs once by canonical XML position and reuse that mapping.
export function matchExampleParameterIds(actualXml, expectedXml, label) {
  const parameters = /(<parameter uniqueId=")([^"]+)(" name="([^"]+)")/g;
  const actual = Array.from(actualXml.matchAll(parameters));
  const expected = Array.from(expectedXml.matchAll(parameters));
  assert.equal(actual.length, expected.length, label);
  assert.equal(new Set(actual.map((match) => match[2])).size, actual.length, label);
  const generatedNames = new Set(['Pan', 'Width', 'Dual Left', 'Dual Right']);
  const ids = new Map();
  for (const [index, [, , id, , name]] of actual.entries()) {
    const [, , reference, , referenceName] = expected[index];
    assert.equal(name, referenceName, label);
    if (generatedNames.has(name)) ids.set(id, reference);
    else assert.equal(id, reference, label + ' authored parameter ID');
  }
  return (xml) => xml.replace(parameters, (_, head, id, tail) => head + (ids.get(id) ?? id) + tail);
}
