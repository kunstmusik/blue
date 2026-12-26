// The Electron writer can snap past a slider boundary then clamp the
// result on reload. Refuse the unstable input before replacing a project.
import assert from 'node:assert/strict';
import { builder, widget } from './project4.mjs';

export async function checkWidgetStability({ page, inspect, rust, readProjectXml }) {
  const project = (control) =>
    '<blueData version="2.10.1"><arrangement><instrumentAssignment arrangementId="1">' +
    builder(control, '; inert') +
    '</instrumentAssignment></arrangement></blueData>';
  const coarse = '<resolution>10</resolution>';
  const initial = project(
    widget('HSlider', 's', '<maximum>30</maximum><value>17</value>' + coarse),
  );
  await inspect(initial, page, false, (saved) => assert.ok(saved.includes('<value>20</value>')));
  const invalid = [];
  for (const [kind, max, raw, fields, first] of [
    ['HSlider', 19, 17, coarse, 20],
    ['VSlider', 1.08, 1.06, '<resolution>0.5</resolution><bdresolution>0.1</bdresolution>', 1.1],
  ]) {
    const xml = project(
      widget(kind, 's', '<maximum>' + max + '</maximum><value>' + raw + '</value>' + fields),
    );
    const save = readProjectXml(xml).value.saveToString();
    const second = readProjectXml(save).value.saveToString();
    assert.ok(save.includes('<value>' + first + '</value>'));
    assert.ok(second.includes('<value>' + max + '</value>'));
    const { report } = await rust(xml, undefined, page);
    assert.equal(report.ok, false);
    const error = report.diagnostics.find((d) => d.severity === 'error');
    assert.equal(error.code, 'value');
    assert.ok(error.path.endsWith('/bsbObject[1]/value[1]'));
    invalid.push(xml);
  }
  const conflict = project(widget('Label', 'a', '<id>b</id>').replace('uniqueId=', 'id='));
  const { report } = await rust(conflict, undefined, page);
  assert.equal(report.ok, false);
  assert.ok(report.diagnostics[0].path.endsWith('/bsbObject[1]/@id'));
  assert.ok(readProjectXml(conflict).diagnostics[0].path.endsWith('/@uniqueId'));
  invalid.push(conflict);
  console.log('Widget stability: 1 accepted, 3 rejected');
  return { initial, invalid };
}
