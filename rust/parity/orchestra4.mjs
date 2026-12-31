// Complete canonical saves + CSD pairs, with stable authored channel parameter IDs.
export function orchestraCases({ add, canonical, sparse, rejectSubset }) {
  const append = (xml, body) => xml.replace('</arrangement>', body + '</arrangement>');
  const assignment = (id, family = 'Generic', enabled = true) =>
    `<instrumentAssignment arrangementId="${id}" isEnabled="${enabled}"><instrument type="blue.orchestra.${family}Instrument"><name>Voice</name><globalOrc>gi&lt;INSTR_NAME&gt; init 1</globalOrc><globalSco>; voice &lt;INSTR_NAME&gt;</globalSco><instrumentText>; &lt;INSTR_ID&gt;</instrumentText></instrument></instrumentAssignment>`;
  add(
    'address second assigned instrument',
    append(canonical, assignment(7) + assignment('JS', 'JavaScript', false)).replace(
      '<name>Sine</name>',
      '<name>Voice</name>',
    ),
    {
      change: { title: 'Orchestra', scoreText: 'i7 0 2 660 0.25' },
      instrumentText: '; edited voice & <INSTR_ID>\naTone oscili p5, p4\nouts aTone, aTone',
    },
  );
  add(
    'ordered assignments and disabled maximum',
    append(
      canonical,
      assignment('Lead') + assignment(7) + assignment(12, 'Generic', false),
    ).replace('<renderEndTime>-1', '<renderEndTime>4'),
  );
  add(
    'inactive script assignments',
    append(canonical, assignment('Py', 'Python', false) + assignment('JS', 'JavaScript', false)),
  );
  const library =
    '<instrumentLibrary><instrumentCategory isRoot="true"><instrumentCategory isRoot="false" categoryName="keyboards"><instrument type="blue.orchestra.GenericInstrument"><name>Keys</name><instrumentText>; voice &lt;INSTR_ID&gt;</instrumentText></instrument></instrumentCategory></instrumentCategory></instrumentLibrary>';
  const historical = append(
    sparse.replace('<arrangement>', library + '<arrangement>'),
    '<instrumentAssignment id="2" instrumentId="0:0"/><instrumentAssignment id="3" instrumentId="0:0"/>',
  );
  add('historical library cloned twice', historical);
  rejectSubset(
    'unused historical categories',
    historical
      .replace(
        '<instrumentCategory isRoot="false"',
        '<instrumentCategory/><instrumentCategory isRoot="false"',
      )
      .replaceAll('0:0"', '1:0"'),
  );
  add(
    'disabled mixer output rewrite',
    sparse.replace('outs aout, aout', 'blueMixerOut "Aux", aout, limit(aout,0,1) ; stereo'),
  );
  add('master enabled', canonical.replace('<enabled>false</enabled>', '<enabled>true</enabled>'));
  const curve = canonical
    .replace('<enabled>false', '<enabled>true')
    .replace('automationEnabled="false"', 'automationEnabled="true"')
    .replace(
      /<line [^>]*?\/>/,
      (s) =>
        s.slice(0, -2) +
        '><linePoint x="0" y="-12"/><linePoint x="1" y="-6"/><linePoint x="2" y="0"/></line>',
    );
  add('linear master volume automation', curve);
  add(
    'clipped master volume automation',
    curve
      .replace('<renderStartTime>0', '<renderStartTime>0.5')
      .replace('<renderEndTime>-1', '<renderEndTime>1.5'),
  );
  add('master pan retained', canonical.replace('<pan>0.5</pan>', '<pan>0.9</pan>'));
  const master = canonical.match(/<channel>[\s\S]*?<\/channel>/)[0];
  const source = master
    .replace('<channel>', '<channel association="1">')
    .replace('Master', 'Lead')
    .replace('Master', 'Bus')
    .replaceAll('fixture-master', 'lead')
    .replace('<level>0.0', '<level>-4.5');
  const bus = master.replace('Master', 'Bus').replaceAll('fixture-master', 'bus');
  const routed = canonical
    .replace('<enabled>false', '<enabled>true')
    .replace('outs aout, aout', 'blueMixerOut aout, aout')
    .replace('<extraRenderTime>0.0', '<extraRenderTime>1.5')
    .replace(/<channelList [^>]*?\/>/, (s) => s.slice(0, -2) + '>' + source + '</channelList>')
    .replace(/<channelList [^>]*?\/>/, (s) => s.slice(0, -2) + '>' + bus + '</channelList>');
  add('routed source bus and tail', routed);
  add(
    'muted source with readback',
    routed
      .replace('<muted>false', '<muted>true')
      .replace('blueMixerOut aout, aout', 'aL, aR blueMixerIn&#10;blueMixerOut aL, aR'),
  );
  rejectSubset('cross-channel identity collision', routed.replace('lead-0', 'bus-0'));

  const effect = (style, name) =>
    `<effect><style>${style}</style><name>${name}</name><code>aout1 = ain1 * 0.5&#10;aout2 = ain2 * 0.5</code></effect>`;
  const chain = (bin, items) =>
    routed.replace(
      `<effectsChain bin="${bin}"/>`,
      `<effectsChain bin="${bin}">${items}</effectsChain>`,
    );
  add(
    'ordered classic and modern effect UDOs',
    chain('pre', effect('CLASSIC', 'First') + effect('MODERN', 'Last')),
  );
  // Check activation independently of the Java UI's Arrangement listener.
  // A missing source falls back to Master. Preserve any unrelated insert.
  const missing = canonical
    .replace('<enabled>false', '<enabled>true')
    .replace('outs aout, aout', 'blueMixerOut aout, aout');
  add('arrangement without an instrument strip', missing);
  const send =
    '<send><sendChannel>Bus</sendChannel><level>0.25</level><parameter uniqueId="send-gain" name="Send Amount" label="" min="0" max="1" value="0.25"/></send>';
  add('post send with effect', chain('post', effect('MODERN', 'Gain') + send));
  add('muted pre send', chain('pre', send).replace('<muted>false', '<muted>true'));
  const panner = routed
    .replace('panningEnabled="false"', 'panningEnabled="true"')
    .replace('panLawDb="-3"', 'panLawDb="-4.5"')
    .replace('panOffCenterBoost="false"', 'panOffCenterBoost="true"');
  add(
    'panner balance stereo and dual',
    panner.replace('balance', 'dualPan').replace('balance', 'stereoPan'),
  );
  add(
    'mono mixer output bypasses stereo panning',
    panner.replace('<channels>2', '<channels>1').replace('<diskChannels>2', '<diskChannels>1'),
    { csdIncludes: ['nchnls=1', 'outc ga_bluesub_Master_0'] },
  );
  add(
    'disabled project with retained effects',
    chain('pre', effect('MODERN', 'Inactive')).replace('<enabled>true', '<enabled>false'),
  );
  for (const lists of [
    '<parameterList/><bsbParameterList/>',
    '<bsbParameterList/><parameterList/>',
  ]) {
    add(
      'competing effect parameter lists ' + lists,
      chain('pre', '<effect>' + lists + '</effect>'),
      { reject: true },
    );
  }

  const group = routed.replace(
    /<channelList listName="Orchestra" list="channels">([\s\S]*?)<\/channelList>/,
    '<channelListGroups><channelList listName="Studio" association="tracks">$1</channelList></channelListGroups><channelList listName="Orchestra" list="channels"/>',
  );
  add(
    'grouped sources with retained meters',
    group
      .replace('<enableMeters>false', '<enableMeters>true')
      .replace('peak-rms-linear-plus-6', 'k14-rms-peak'),
  );
  const extraBus = bus
    .replaceAll('bus-', 'room-')
    .replace('Bus', 'Room !')
    .replace('<level>0.0', '<level>-5.0');
  add(
    'subchannel graph and escaped aliases',
    routed
      .replace(bus, bus + extraBus.replace('<outChannel>Master', '<outChannel>Bus'))
      .replace('blueMixerOut aout', 'blueMixerOut "Room !", aout'),
  );
  const bsb = (id) =>
    `<instrumentAssignment arrangementId="${id}"><instrument type="blue.orchestra.BlueSynthBuilder"><name>Hold</name><instrumentText>; patch</instrumentText><alwaysOnInstrumentText>; always &lt;INSTR_ID&gt; &lt;INSTR_NAME&gt;</alwaysOnInstrumentText></instrument></instrumentAssignment>`;
  add(
    'named and numbered BSB helpers',
    append(canonical, bsb('8') + bsb('Hold')).replace('<renderEndTime>-1', '<renderEndTime>4'),
  );

  const stepped = curve
    .replace('bdresolution="-1"', 'bdresolution="1.50"')
    .replace('x="2" y="0"', 'x="2" y="-12"');
  add('scale-preserving stepped automation', stepped);
  add(
    'clipped descending legacy resolution',
    stepped
      .replace('bdresolution="1.50"', 'resolution="1.5"')
      .replace('<renderStartTime>0', '<renderStartTime>1.375'),
  );
  add(
    'legacy normalized volume points',
    curve
      .replace('version="2" max="12.0"', 'version="1" max="12.0"')
      .replace(/<linePoint[^]*?<\/line>/, '<points>0,0.5 1,0.75 2,1</points></line>'),
  );
  add(
    'discontinuous volume automation',
    curve.replace('<linePoint x="1"', '<linePoint x="1" y="-9"/><linePoint x="1"'),
  );
  const gain =
    '<effect><name>Gain</name><code>aout1 = ain1 * &lt;gain&gt;&#10;aout2 = ain2 * &lt;gain&gt;</code><bsbParameterList><parameter uniqueId="fx-gain" name="gain" value="0.75"/></bsbParameterList></effect>';
  add('effect parameters and legacy container', chain('pre', gain));
  add(
    'unmatched strip retains its effect, parameter and route',
    chain('pre', gain).replace('association="1"', 'association="99"'),
  );
  add(
    'automated post effect with pre send',
    chain(
      'post',
      gain.replace(
        'value="0.75"/>',
        'value="0.75" automationEnabled="true"><line min="0" max="1" version="2"><linePoint x="0" y="0.1"/><linePoint x="1.5" y="0.8"/></line></parameter>',
      ),
    ).replace('<effectsChain bin="pre"/>', '<effectsChain bin="pre">' + send + '</effectsChain>'),
  );
  const withDependency = (multiplier) =>
    `<effect><name>Apply</name><code>aout1 ScaleValue ain1&#10;aout2 ScaleValue ain2</code><opcodeList><udo><opcodeName>ScaleValue</opcodeName><inTypes>a</inTypes><outTypes>a</outTypes><codeBody>ain xin&#10;xout ain * ${multiplier}</codeBody></udo></opcodeList></effect>`;
  add(
    'shared and conflicting effect dependencies',
    chain('post', withDependency(1) + withDependency(1) + withDependency(2)),
  );
  add(
    'legacy step curve alias',
    curve
      .replace('curve="LINEAR" ', '')
      .replace('<line name=""', '<line curveType="CONSTANT" name=""')
      .replace('<renderStartTime>0', '<renderStartTime>0.25'),
  );
  add(
    'exponential curve',
    curve
      .replace('curve="LINEAR"', 'curve="EXPONENTIAL"')
      .replace('y="-12"', 'y="1"')
      .replace('y="-6"', 'y="4"')
      .replace('<renderStartTime>0', '<renderStartTime>0.5'),
  );
  add(
    'scientific resolution scale retained',
    canonical.replace('bdresolution="-1"', 'bdresolution="1.20e-7"'),
  );
  add(
    'disabled processor and parameter retained',
    chain('post', gain.replace('<effect>', '<effect><enabled>false</enabled>')),
  );
  add(
    'disabled send leaves bus unused',
    chain('pre', send.replace('<send>', '<send><enabled>false</enabled>')).replace(
      '<outChannel>Bus',
      '<outChannel>Master',
    ),
  );
  add(
    'quoted bus with comment punctuation',
    routed
      .replaceAll('Bus', 'FX, Room;1')
      .replace(
        'blueMixerOut aout, aout',
        'blueMixerOut("FX, Room;1", aout, limit(aout, 0, 1)) // routed',
      ),
  );
  add(
    'embedded mixer pseudo-opcodes in comments',
    routed.replace(
      'blueMixerOut aout, aout',
      '/*&#10;blueMixerOut silence, silence&#10;*/ blueMixerOut aout, /* left */ aout ; stereo',
    ),
  );
  add(
    'multiline Csound literal with mixer opcode',
    routed.replace(
      'blueMixerOut aout, aout',
      'Stext = {{&#10;blueMixerOut aFake, aFake&#10;}}&#10;blueMixerOut(aout,aout)',
    ),
  );
}
