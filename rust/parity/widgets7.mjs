import { builder, widget } from './project4.mjs';

export function widgetCases({ add, canonical }) {
  const project = (controls, text = '; widget') =>
    canonical.replace(
      '</arrangement>',
      '<instrumentAssignment arrangementId="7">' +
        builder(controls, text) +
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
    ),
    { compile: null },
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
export const widgetResources = [
  ['instrument', synth],
  ['effect', effect],
  ['instrument', builder(inverted, '; widgets7'), true],
  ['effect', effect.replace('varName="gain"', 'name="other" varName="gain"'), true],
];
