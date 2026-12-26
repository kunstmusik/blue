import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { builder, widget } from './project4.mjs';

// The fixtures have one duplicate and no missing IDs. Match just the fresh
// UUID on the affected control, leaving every other byte under comparison.
export function repairedWidgetXml(xml, diagnostics, family) {
  assert.deepEqual(
    diagnostics.map((d) => d.code),
    ['R-BSB-IDENTITY'],
  );
  const generated = [
    ...xml.matchAll(
      /<bsbObject type="blue\.orchestra\.blueSynthBuilder\.BSB(\w+)"[^>]* uniqueId="(w-[0-9a-f-]{36})"/g,
    ),
  ];
  assert.equal(generated.length, 1);
  const [[tag, kind, id]] = generated;
  assert.equal(kind, family);
  assert.ok(!xml.includes('uniqueId="bsb-0"'));
  return xml.replace(tag, tag.replace(id, 'bsb-0'));
}

export function widgetCases({ add, canonical }) {
  const study = readFileSync(new URL('../fixtures/bsb-controls.blue', import.meta.url), 'utf8');
  add('widgets7 control study', study, { csdIncludes: ['gk_blue_auto0 init 0.25'] });
  add('widgets7 repair duplicate control', study.replace('uniqueId="tone"', 'uniqueId="amount"'), {
    repairedWidget: 'CheckBox',
    csdIncludes: ['gk_blue_auto0 init 0.25'],
  });
  add(
    'widgets7 root shares nested control ID',
    study.replace('BSBGroup">', 'BSBGroup" uniqueId="gain-control">'),
    {
      csdIncludes: ['gk_blue_auto0 init 0.25'],
    },
  );
  const project = (controls, text = '; widget', other = '') =>
    canonical.replace(
      '</arrangement>',
      '<instrumentAssignment arrangementId="7">' +
        builder(controls, text, other) +
        '</instrumentAssignment></arrangement>',
    );
  add(
    'widgets7 duplicate line name',
    project(lines.replace('name="tail"', 'name="gain"'), '; &lt;env_gain&gt;'),
  );
  const automated = dropdown.replace(
    '<selectedIndex>',
    '<automationAllowed>true</automationAllowed><selectedIndex>',
  );
  add(
    'widgets7 trimmed parameter',
    project(automated.replace('>pick<', '> mode <'), '; &lt; mode &gt;').replace(
      '</graphicInterface>',
      '</graphicInterface><bsbParameterList><parameter name="mode" uniqueId="mode-param" min="0" max="1" value="1" bdresolution="1"/></bsbParameterList>',
    ),
  );
  add('widgets7 blank parameter', project(automated.replace('>pick<', '>   <')));
  add('widgets7 historical metadata', project(historical, 'kGain init &lt;gain&gt;'), {
    csdIncludes: ['kGain init 0.25'],
  });
  for (const [name, control] of invalidMetadata)
    add('widgets7 historical reject ' + name, project(control), { reject: true });
  add('widgets7 inverted value', project(inverted), { reject: true });
  add(
    'widgets7 legacy controls',
    project(
      dropdown + file + channel + lines,
      '; &lt;pick&gt; &lt;sample&gt; &lt;send&gt; &lt;env_gain&gt; &lt;env_tail&gt;',
    ),
  );
  add(
    'widgets7 modern line',
    project(
      lines.replace(
        '<commaSeparated>true</commaSeparated>',
        '<separatorType>Single Quote</separatorType><leadingZero>false</leadingZero><relativeXValues>false</relativeXValues>',
      ),
      '; &lt;env_gain&gt;',
    ),
  );
  add(
    'widgets7 defaults',
    project(
      ['Dropdown', 'FileSelector', 'SubChannelDropdown', 'LineObject']
        .map((kind) => widget(kind, kind, ''))
        .join(''),
    ),
  );
  add(
    'widgets7 retained string channel',
    project(
      file.replace('</bsbObject>', '<stringChannelEnabled>true</stringChannelEnabled></bsbObject>'),
      '; &lt;sample&gt;',
    ),
  );
  for (const [name, xml] of [
    ['item attribute', dropdown.replace('uniqueId="a"', 'extra="x"')],
    ['channel field', channel.replace('</bsbObject>', '<fileName/></bsbObject>')],
    [
      'file boolean',
      file.replace(
        '</bsbObject>',
        '<stringChannelEnabled>maybe</stringChannelEnabled></bsbObject>',
      ),
    ],
    ['line aliases', lines.replace('varName="gain"', 'name="other" varName="gain"')],
  ])
    add('widgets7 reject ' + name, project(xml), { reject: true });
  add('widgets7 bank and XY values', project(multiControls, multiCode), {
    csdIncludes: [
      'kBanks init 0.15 + 2 * 1.025 + 3 * 0.25 + 4 * 0',
      'kAxes init 0 + 2 * 25 + 3 * 1.25 + 4 * -2',
      'kMid init 0.5 + 0.5',
      '; <privateChild> is not a public replacement',
    ],
  });
  add(
    'widgets7 bank and XY automation',
    project(automatedControls, multiCode, automatedParameters),
    {
      csdIncludes: [
        'kBanks init gk_blue_auto0 + 2 * gk_blue_auto1 + 3 * gk_blue_auto2 + 4 * gk_blue_auto3',
        'kAxes init gk_blue_auto4 + 2 * gk_blue_auto5 + 3 * 1.25 + 4 * -2',
        'gk_blue_auto1 init 0.6',
        'gk_blue_auto4 init 3',
      ],
    },
  );
  // Overwriting the bank key leaves it ahead of the token introduced by the
  // new value, so both substitutions still run in their original order.
  const overwrittenBank =
    horizontal +
    widget('TextField', 'end', '<objectName>end</objectName><value>7</value>') +
    widget(
      'TextField',
      'overwrite',
      '<objectName>horizontal_0</objectName><value>&lt;end&gt;</value>',
    );
  const overwriteCode = 'kOverwrite init &lt;horizontal_0&gt;';
  const overwriteCsd = { csdIncludes: ['kOverwrite init 7'] };
  add('widgets7 bank replacement order', project(overwrittenBank, overwriteCode), overwriteCsd);
  add(
    'widgets7 bank replacement order with parameter',
    project(
      overwrittenBank,
      overwriteCode,
      '<bsbParameterList><parameter uniqueId="overwritten" name="horizontal_0" value="0.8"/></bsbParameterList>',
    ),
    overwriteCsd,
  );
  add(
    'widgets7 bank default child value from authored bound',
    project(
      widget(
        'VSliderBank',
        'with-minimum',
        '<objectName>withMinimum</objectName>' +
          widget('VSlider', 'default', '<minimum>0.5</minimum>', 2),
      ),
      'kDefault init &lt;withMinimum_0&gt;',
    ),
    { csdIncludes: ['kDefault init 0.5'] },
  );
  const coarseBank = (name, step) =>
    widget(
      'HSliderBank',
      name,
      '<objectName>' +
        name +
        '</objectName><maximum>100</maximum>' +
        step +
        widget('HSlider', name + '-slider', '<value>17</value>', 2),
    );
  add(
    'widgets7 bank coarse legacy and exact resolution',
    project(
      coarseBank('legacy', '<resolution>10</resolution>') +
        coarseBank('exact', '<bdresolution>10</bdresolution>'),
      'kCoarse init &lt;legacy_0&gt; + &lt;exact_0&gt;',
    ),
    { csdIncludes: ['kCoarse init 20 + 10'] },
  );
  add(
    'widgets7 bank and XY effect',
    canonical
      .replace('<enabled>false</enabled>', '<enabled>true</enabled>')
      .replace(
        '<effectsChain bin="post"/>',
        '<effectsChain bin="post">' + multiEffect + '</effectsChain>',
      ),
    { csdIncludes: ['aout1 = ain1 * (0.15 + 0)', 'aout2 = ain2 * (0.25 + 25)'] },
  );
  for (const [name, control] of malformedMultiControls)
    add('widgets7 bank and XY reject ' + name, project(control), { reject: true });
}

const dropdown = widget(
  'Dropdown',
  'choices',
  '<objectName>pick</objectName><selectedIndex>1</selectedIndex><randomizable>false</randomizable>' +
    '<bsbDropdownItemList><bsbDropdownItem uniqueId="a"><name>&lt;font size="5"&gt;First&lt;/font&gt;</name><value>2</value></bsbDropdownItem>' +
    '<bsbDropdownItem uniqueId="b"><name>Second</name><value> 4 &amp; 6 </value></bsbDropdownItem></bsbDropdownItemList>',
);
const file = widget(
  'FileSelector',
  'file',
  '<objectName>sample</objectName><fileName>C:\\music\\A &amp; B.wav</fileName><textFieldWidth>222</textFieldWidth>',
);
const channel = widget(
  'SubChannelDropdown',
  'channel',
  '<objectName>send</objectName><channelOutput>Bus A</channelOutput>',
);
const lines = widget(
  'LineObject',
  'curve',
  '<objectName>env</objectName><xMax>2.5</xMax><commaSeparated>true</commaSeparated><locked>true</locked>' +
    '<lines><line varName="gain" min="-1" max="1" resolution="0.25" rightBound="true"><points>0,0.5 0.25,1 1,0</points></line>' +
    '<line name="tail" version="2" min="2" max="5" bdresolution="0.010" color="0xff00aaff"><linePoint x="0" y="3"/></line></lines>',
);

const inverted = widget(
  'Value',
  'inverted',
  '<objectName>limit</objectName><automationAllowed>true</automationAllowed><minimum>8</minimum><maximum>2</maximum>',
);
const synth = builder(dropdown + file + channel + lines, '; widgets7');
const effect =
  '<effect><name>widgets7</name>' +
  synth.match(/<graphicInterface>[\s\S]*?<\/graphicInterface>/)[0] +
  '</effect>';
// Keep all historical widget IDs explicit so live XML comparisons also
// exercise the position of parameterName in each widget's canonical output.
const step = '<resolution>0.5</resolution>';
const exact = '<bdresolution>0.250</bdresolution>';
const historical = widget(
  'Group',
  'nested',
  '<parameterName> Group &amp; controls </parameterName>' +
    [
      ['HSlider', '<objectName>gain</objectName><value>0.26</value>' + step + exact],
      ['VSlider', exact + step + '<value>0.48</value>'],
      ['Knob', '<id>Knob</id><value>0.75</value>'],
      ['CheckBox', '<selected>true</selected>'],
      ['TextField', '<value> a &amp; b </value>'],
      ['Value', '<defaultValue>0.7</defaultValue>'],
      ['Label', '<label>Controls</label>'],
      ['Dropdown', ''],
      ['SubChannelDropdown', ''],
      ['LineObject', ''],
      ['FileSelector', ''],
    ]
      .map(([kind, fields], index) => {
        const control = widget(
          kind,
          kind,
          fields + '<parameterName> p-' + kind + ' </parameterName>',
        );
        return index % 2
          ? control.replace(' uniqueId="' + kind + '">', '><id>' + kind + '</id>')
          : control.replace('uniqueId=', 'id=');
      })
      .join(''),
).replace('uniqueId="nested"', 'id="nested" groupName="Low &amp; high"');
const invalidMetadata = [
  ['id attribute', historical.replace('id="HSlider"', 'uniqueId="other" id="HSlider"')],
  [
    'id element',
    historical.replace('id="Knob"', 'uniqueId="Knob"').replace('<id>Knob', '<id>other'),
  ],
  ['zero width', historical.replace('<parameterName>', '<width>0</width><parameterName>')],
  [
    'negative slider length',
    historical.replace('<value>0.26', '<sliderWidth>-1</sliderWidth><value>0.26'),
  ],
  [
    'group name',
    historical.replace('<parameterName>', '<groupName>Other</groupName><parameterName>'),
  ],
  ['ignored legacy step', historical.replace(step, '<resolution>bad</resolution>')],
  ['exact step', historical.replace(exact, '<bdresolution>bad</bdresolution>')],
];
const historicalSynth = builder(historical, '; historical controls');
const historicalEffect =
  '<effect><name>historical controls</name>' +
  historicalSynth.match(/<graphicInterface>[\s\S]*?<\/graphicInterface>/)[0] +
  '</effect>';
const signed = widget(
  'LineObject',
  'signed',
  '<objectName>envelope</objectName><lines><line name="gain" version="2" min="0" max="1">' +
    '<linePoint x="0.75" y="1"/><linePoint x="0.5" y="0"/></line></lines>',
);
const signedSynth = builder(signed, '; inert');
const signedEffect = '<effect><graphicInterface>' + signed + '</graphicInterface></effect>';
export const duplicateWidgets = new Set(
  [historicalSynth, historicalEffect].map((xml) =>
    xml.replace('<id>VSlider</id>', '<id>HSlider</id>'),
  ),
);
export const widgetResources = [
  ...Array.from(duplicateWidgets, (xml) => [
    xml.startsWith('<effect>') ? 'effect' : 'instrument',
    xml,
  ]),
  ['instrument', signedSynth],
  ['effect', signedEffect],
  [
    'instrument',
    builder(
      widget(
        'Label',
        'legacy',
        '<label>Fine</label><font><name>Roboto</name><size>0.25</size><style>2</style></font>',
      ),
      '; inert',
    ),
  ],
  ['instrument', historicalSynth],
  ['effect', historicalEffect],
  ['instrument', builder(invalidMetadata[1][1], '; conflict'), true],
  ['effect', historicalEffect.replace('id="nested"', 'id="nested" uniqueId="other"'), true],
  ['instrument', synth],
  ['effect', effect],
  ['instrument', builder(inverted, '; widgets7'), true],
  ['effect', effect.replace('varName="gain"', 'name="other" varName="gain"'), true],
];

// Explicit child identities keep the cross-implementation XML exact. Distinct
// child bounds and stale child steps expose premature clamping or quantization.
const horizontal = widget(
  'HSliderBank',
  'horizontal',
  '<objectName>horizontal</objectName><x>-7</x><y>19</y><minimum>-1</minimum><maximum>1.025</maximum>' +
    '<sliderWidth>93</sliderWidth><gap>0</gap><bdresolution>0.050</bdresolution><resolution>0.5</resolution>' +
    '<valueDisplayEnabled>false</valueDisplayEnabled><randomizable>false</randomizable>' +
    widget(
      'HSlider',
      'left',
      '<objectName>privateChild</objectName><comment>Left &amp; center</comment>' +
        '<x>2</x><y>-3</y><minimum>0</minimum><maximum>0.1</maximum><value>0.176</value>' +
        '<bdresolution>0.5</bdresolution><sliderWidth>73</sliderWidth><randomizable>false</randomizable>' +
        '<automationAllowed>true</automationAllowed><parameterName>child binding</parameterName>',
      2,
    ) +
    widget(
      'HSlider',
      'right',
      '<value>1.025</value><resolution>0.25</resolution><valueDisplayEnabled>false</valueDisplayEnabled>',
    ),
);
const vertical = widget(
  'VSliderBank',
  'vertical',
  '<objectName>vertical</objectName><resolution>0.125</resolution><sliderHeight>81</sliderHeight>' +
    widget('VSlider', 'low', '<value>0.32</value><bdresolution>1</bdresolution>', 2) +
    widget('VSlider', 'high', ''),
);
const legacyXY = widget(
  'XYController',
  'point',
  '<objectName>point</objectName><xValue>0.25</xValue><yValue>0.75</yValue>' +
    '<xMin>-2</xMin><xMax>6</xMax><yMin>10</yMin><yMax>30</yMax>' +
    '<width>145</width><height>117</height><randomizable>false</randomizable>',
);
const modernXY = widget(
  'XYController',
  'modern',
  '<objectName>modern</objectName><xValue>1.25</xValue><yValue>-2</yValue><valueDisplayEnabled>false</valueDisplayEnabled>',
  2,
);
const defaultXY = widget('XYController', 'midpoint', '<objectName>midpoint</objectName>');
const multiControls = widget(
  'Group',
  'multi',
  '<groupName>Banks &amp; axes</groupName>' +
    horizontal +
    vertical +
    legacyXY +
    modernXY +
    defaultXY,
);
const multiCode =
  'kBanks init &lt;horizontal_0&gt; + 2 * &lt;horizontal_1&gt; + 3 * &lt;vertical_0&gt; + 4 * &lt;vertical_1&gt;' +
  '&#10;kAxes init &lt;pointX&gt; + 2 * &lt;pointY&gt; + 3 * &lt;modernX&gt; + 4 * &lt;modernY&gt;' +
  '&#10;kMid init &lt;midpointX&gt; + &lt;midpointY&gt;' +
  '&#10;; &lt;privateChild&gt; is not a public replacement';

const automatedControls = multiControls.replace(
  '<sliderHeight>81</sliderHeight>',
  '<sliderHeight>81</sliderHeight><automationAllowed>true</automationAllowed>',
);
const automatedParameters =
  '<bsbParameterList>' +
  [
    ['horizontal_0', '0.8', '-1', '1.025', '0.010', true],
    ['horizontal_1', '0.6', '-1', '1.025', '0.2', false],
    ['vertical_0', '0.625', '0', '1', '0.125', false],
    ['vertical_1', '0.875', '0', '1', '0.125', true],
    ['pointX', '3', '-2', '6', '-1', false],
    ['pointY', '20', '10', '30', '-1', true],
  ]
    .map(
      ([name, value, min, max, step, enabled]) =>
        `<parameter name="${name}" uniqueId="parameter-${name}" min="${min}" max="${max}" value="${value}" bdresolution="${step}" automationEnabled="${enabled}">` +
        (enabled
          ? `<line min="${min}" max="${max}" version="2"><linePoint x="0" y="${value}"/><linePoint x="2" y="${min}"/></line>`
          : '') +
        '</parameter>',
    )
    .join('') +
  '</bsbParameterList>';

const multiSynth = builder(multiControls, multiCode);
const multiEffect =
  '<effect><name>Bank and XY effect</name><code>aout1 = ain1 * (&lt;horizontal_0&gt; + &lt;pointX&gt;)' +
  '&#10;aout2 = ain2 * (&lt;vertical_0&gt; + &lt;pointY&gt;)</code>' +
  multiSynth.match(/<graphicInterface>[\s\S]*?<\/graphicInterface>/)[0] +
  '</effect>';

const malformedMultiControls = [
  ['wrong child orientation', horizontal.replace('.BSBHSlider"', '.BSBVSlider"')],
  ['wrong child payload', vertical.replace('<value>0.32', '<label>bad</label><value>0.32')],
  ['invalid bank step', horizontal.replace('0.050', 'not-a-decimal')],
  ['negative gap', horizontal.replace('<gap>0', '<gap>-1')],
  ['unknown XY version', modernXY.replace('version="2"', 'version="3"')],
  ['inverted XY bounds', legacyXY.replace('<xMin>-2', '<xMin>7')],
  ['nonfinite historical XY conversion', legacyXY.replace('<xValue>0.25', '<xValue>1e308')],
  [
    'conflicting child identity aliases',
    horizontal.replace('uniqueId="left"', 'uniqueId="left" id="other"'),
  ],
];

export const bankResources = [
  ['instrument', builder(automatedControls, multiCode, automatedParameters)],
  ['effect', multiEffect],
  ['instrument', builder(malformedMultiControls[0][1], multiCode), true],
  ['effect', multiEffect.replace('<xMax>6', '<xMax>-3'), true],
];
