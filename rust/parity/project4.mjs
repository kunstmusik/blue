// Independently authored XML inputs. Expected canonical XML, CSDs, diagnostics
// and bindings come from the TypeScript model at test time.
export const classic =
  '<udo><opcodeName>Gain</opcodeName><outTypes>a</outTypes><inTypes>ak</inTypes><codeBody>asig, kgain xin\n xout asig * kgain</codeBody><comments> a &amp; b </comments></udo>';
export const modern =
  '<udo><style>MODERN</style><opcodeName>Pair</opcodeName><outTypes>a, a</outTypes><inputArguments>x:a</inputArguments><codeBody>xout x, x\n\n</codeBody></udo>';
export const preset =
  '<presetGroup name="Voices" currentPresetUniqueId="id1"><presetGroup name="Nested"><preset uniqueId="id1" name="Soft"><setting name="z">  2  </setting><setting name="a">A &amp; B</setting></preset></presetGroup><preset name="Hard" uniqueId="id2"/></presetGroup>';
export const widget = (family, id, fields, version) =>
  `<bsbObject type="blue.orchestra.blueSynthBuilder.BSB${family}" uniqueId="${id}"${version ? ` version="${version}"` : ''}>${fields}</bsbObject>`;
export const builder = (
  controls,
  body,
  other = '',
) => `<instrument type="blue.orchestra.BlueSynthBuilder" editEnabled="false"><name>Synth</name>
<instrumentText>${body}</instrumentText><graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup"><groupName>Example</groupName>${controls}</bsbObject></graphicInterface>${other}</instrument>`;
export const controls =
  widget('Value', 'value-1', '<objectName>gain</objectName><defaultValue>0.25</defaultValue>') +
  widget('TextField', 'voice-1', '<objectName>pitch</objectName><value>660</value>') +
  widget('CheckBox', 'enabled-1', '<objectName>on</objectName><selected>true</selected>') +
  widget('Label', 'label-1', '<label> Voices &amp; notes </label>') +
  // Version 2 reads the explicit font. Legacy labels derive it from the text.
  widget(
    'Label',
    'label-small',
    '<label>Fine</label><font><name>Blue Test Family</name><size>8</size><style>3</style></font>',
    2,
  );
export const oldEffect =
  '<effect><name>Mono</name><numIns>1</numIns><numOuts>1</numOuts><code>aout1 = ain1</code><bsbParameterList/></effect>';

export function projectCases4({ add, canonical, sparse, replace, rejectSubset }) {
  const bad = (name, xml) => add(name, xml, { reject: true });
  const project = (body) => replace(canonical, '</globalOrcSco>', '</globalOrcSco>' + body);
  const markers = (body) =>
    replace(canonical, '<markersList/>', '<markersList>' + body + '</markersList>');
  const marker = (name, type, body) =>
    `<marker name="${name}"><time type="${type}">${body}</time></marker>`;
  const bar = '<bar>2</bar><beat>3</beat>';
  add(
    'mixed marker bases and aliases',
    markers(
      '<marker time="2.5" name="A &amp; B"><timePosition>2.50</timePosition></marker><marker>3</marker><marker/>' +
        marker('frame', 'FrameValue', '<frameCount>9007199254740991</frameCount>') +
        marker(
          'clock',
          'TimeValue',
          '<hours>1</hours><minutes>2</minutes><seconds>35</seconds><milliseconds>500</milliseconds>',
        ) +
        marker('seconds', 'SecondsValue', '<seconds>5.25</seconds>') +
        marker('bar', 'BBTTime', bar + '<ticks>123</ticks>') +
        marker('sixteenth', 'BBST', bar + '<sixteenth>3</sixteenth><ticks>5</ticks>') +
        marker('fraction', 'BBF', bar + '<fraction>50</fraction>') +
        marker('before', 'BeatTime', '<csoundBeats>-1</csoundBeats>'),
    ),
  );
  bad('conflicting marker times', markers('<marker time="1"><time>2</time></marker>'));
  bad(
    'conflicting frame aliases',
    markers(marker('bad', 'FRAME', '<frameNumber>2</frameNumber><frameCount>3</frameCount>')),
  );
  bad(
    'invalid marker field',
    markers(marker('bad', 'BBST', bar + '<sixteenth>5</sixteenth><ticks>0</ticks>')),
  );
  const plugin = (inner) =>
    replace(
      canonical,
      '<pluginData/>',
      '<pluginData><blueDataObject bdoType="blue.clojure.project.ClojureProjectData">' +
        inner +
        '</blueDataObject></pluginData>',
    );
  add(
    'project dependencies and scratch whitespace',
    plugin(
      '<clojureLibraryEntry><coordinates>org/key</coordinates><version>0.1</version></clojureLibraryEntry><clojureLibraryEntry/>',
    ).replace('<scratchText>', '<scratchText> &lt;λ&gt;\n  a &amp; b\t'),
  );
  add('present empty project plugin', plugin(''));
  bad(
    'unsupported plugin type',
    plugin('').replace('blue.clojure.project.ClojureProjectData', 'other'),
  );
  bad(
    'dependency shape',
    plugin('<clojureLibraryEntry><version future="1">1</version></clojureLibraryEntry>'),
  );
  add(
    'MIDI tuning and mappings',
    canonical
      .replace('<keyMapping>PCH', '<keyMapping>TUNING_CPS')
      .replace('<velMapping>MIDI', '<velMapping>AMP_0DBFS')
      .replace(
        /<scale>[\s\S]*?<\/scale>/,
        '<scale><scaleName>Just &amp; odd</scaleName><baseFrequency>430.25</baseFrequency><octave>3</octave><ratios><ratio>1</ratio><ratio>1.25</ratio><ratio>1.5</ratio></ratios></scale>',
      ),
  );
  add(
    'MIDI constant expressions',
    canonical
      .replace('>PCH</keyMapping>', '>CONSTANT</keyMapping>')
      .replace('>MIDI</velMapping>', '>CONSTANT</velMapping>')
      .replace('<ampConstant>', '<ampConstant> ampdb(-12) ')
      .replace('<pitchConstant>', '<pitchConstant> 440 '),
  );
  add('MIDI input mappings and canonical reload', canonical, {
    midiInputSteps: [
      { keyMapping: 'MIDI', velocityMapping: 'AMP' },
      { keyMapping: 'OCT', velocityMapping: 'AMP_0DBFS' },
      {
        keyMapping: 'TUNING_CPS',
        scale: {
          name: 'Custom & tritave',
          baseFrequency: 430.25,
          octave: 3,
          ratios: [1, 1.04, 1.11, 1.2, 1.25, 1.3, 1.4, 1.5, 1.6, 1.7, 1.9],
        },
      },
      { keyMapping: 'TUNING_BLUE_PCH', velocityMapping: 'CONSTANT', ampConstant: ' 0x10 ' },
      { keyMapping: 'CONSTANT', pitchConstant: 'ignored & retained', ampConstant: ' -.3e+1 ' },
      { ampConstant: ' ' },
    ],
  });
  bad('empty MIDI ratios', canonical.replace(/<ratios>[\s\S]*?<\/ratios>/, '<ratios/>'));
  bad('negative MIDI ratio', canonical.replace('<ratio>1</ratio>', '<ratio>-2</ratio>'));
  const old = sparse
    .replace('2.10.1', '2.1.9')
    .replace(/\s*<(useZeroDbFS|diskUseZeroDbFS|zeroDbFS|diskZeroDbFS)>.*?<\/\1>/g, '')
    .replace(
      '<score>',
      '<globalOrcSco><globalOrc>  ; keep\n  0dbfs = 1 ; historical\n0dbfs=1 // repeated\n gkValue init 5\n</globalOrc></globalOrcSco><score>',
    );
  add('migrate historical full scale', old);
  // Pin the live TS bug on the exact historical input. Rust gets that
  // same input but must match the complete XML of the intended state.
  const withCode = (code) => old.replace(/<globalOrc>[^<]*/, '<globalOrc>' + code);
  const block = '/*\n0dbfs = 2\n*/';
  for (const [caseName, original, tsBody, retained, active] of [
    ['comment', block, '/*\n*/', block, false],
    ['literal', 'Sx = {{\n0dbfs = 2\n}}', 'Sx = {{\n}}', 'Sx = {{\n0dbfs = 2\n}}', false],
    ['real and commented', block + '\n0dbfs=1 ; real', null, block, true],
  ]) {
    const expected = withCode(retained).replace('2.1.9', '2.1.10');
    add('historical full scale ' + caseName, withCode(original), {
      compile: null,
      historicalFullScale: {
        tsBody,
        expected: active
          ? expected.replace(
              '<projectProperties>',
              '<projectProperties><useZeroDbFS>true</useZeroDbFS><diskUseZeroDbFS>true</diskUseZeroDbFS>',
            )
          : expected,
      },
    });
  }
  bad('contradictory historical full scale', old.replace('0dbfs=1', '0dbfs=2'));
  bad(
    'disabled historical full scale',
    old.replace('<author>', '<useZeroDbFS>false</useZeroDbFS><author>'),
  );
  add(
    'global ftgen and authored table reservations',
    canonical
      .replace('<tables>', '<tables>f2 0 16 10 1\n f 5 0 16 10 1\n; f3\n')
      .replace(
        '<globalOrcSco>\n    <globalOrc>',
        '<globalOrcSco>\n    <globalOrc>giA ftgen -1,0,16,10,1\ngiB ftgen 4,0,16,10,1\n',
      ),
  );
  const ops = (body) =>
    replace(
      canonical,
      /(<\/globalOrcSco>\s*)<opcodeList\/>/,
      '$1<opcodeList>' + body + '</opcodeList>',
    );
  add('project classic and modern opcodes', ops(classic + modern));
  add(
    'redundant signature warning',
    ops(modern.replace('<inputArguments>', '<inTypes/><inputArguments>')),
  );
  bad(
    'opposing opcode signature',
    ops(classic.replace('<inTypes>', '<inputArguments>a</inputArguments><inTypes>')),
  );
  bad('unknown opcode style', ops(modern.replace('MODERN', 'FUTURE')));
  const legacy =
    '<udo>opcode Pair(x:a): (a,a)\n xout x, x\nendop\n\nopcode Tone, a, k\n kfreq xin\n xout oscili(1,kfreq)\nendop</udo>';
  add('legacy declarations', project(legacy).replace(/<\/udo>\s*<opcodeList\/>/, '</udo>'));
  bad('conflicting legacy declarations', project(legacy));
  bad('orphan historical opcode text', project('<udo>not a declaration</udo>'));
  const instrumentOps = (extra) =>
    replace(ops(classic), '<opcodeList/>', '<opcodeList>' + extra + '</opcodeList>');
  add(
    'embedded opcode alias and fresh name',
    instrumentOps(
      classic.replace('Gain', 'Duplicate') + classic.replace('asig * kgain', 'asig * kgain * 2'),
    ).replace('outs aout, aout', 'a1 Duplicate aout, .2\na2 Gain a1, .3\nouts a1, a2'),
  );
  const instrument = (body) =>
    replace(
      canonical,
      '</arrangement>',
      '<instrumentAssignment arrangementId="2">' + body + '</instrumentAssignment></arrangement>',
    );
  const retired = '<uniqueNameManager defaultPrefix="bsbObj" nameIndex="-1"/>';
  const historicalLabels = builder(
    widget(
      'Label',
      'verb',
      '<label>&lt;html&gt;&lt;font size="+1"&gt;ReverbSC&lt;/font&gt;&lt;/html&gt;</label>',
    ) +
      widget(
        'Label',
        'free',
        '<label>&lt;html&gt;&lt;b&gt;&lt;font size="+3"&gt;Freeverbw&lt;/font&gt;&lt;/b&gt;&lt;/html&gt;</label>',
      ),
    'a1 = 0&#10;outs a1,a1',
  ).replace('<graphicInterface>', '<graphicInterface>' + retired);
  add('historical widget naming and label fonts', instrument(historicalLabels));
  bad(
    'malformed retired widget state',
    instrument(historicalLabels.replace('bsbObj"', 'unknown"')),
  );
  add(
    'BSB literal controls and nested presets',
    instrument(
      builder(
        controls,
        'a1 poscil &lt;gain&gt;, &lt;pitch&gt;\nouts a1 * &lt;on&gt;, a1',
        preset + '<bsbParameterList/>',
      ),
    ),
  );
  const slider = widget(
    'HSlider',
    'xy-1',
    '<objectName>level</objectName><automationAllowed>true</automationAllowed><value>0.25</value><bdresolution>0.0100</bdresolution>',
  );
  const fixed =
    '<parameterList><parameter name="level" uniqueId="level-param" value="0.25" bdresolution="0.0100"/></parameterList>';
  const auto =
    '<parameterList><parameter name="level" uniqueId="level-param" min="0" max="1" automationEnabled="true" value="0.25"><line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/><linePoint x="2" y="0.25"/></line></parameter></parameterList>';
  const voiceWith = (params) =>
    instrument(builder(slider, 'a1 oscili &lt;level&gt;, 660&#10;outs a1, a1', params));
  add('BSB slider and exact resolution', voiceWith(fixed));
  add('BSB automation and disk helper', voiceWith(auto));
  const bounded = auto.replace('<line min=', '<line rightBound="true" name="level" min=');
  add('BSB historical bounded parameter line', voiceWith(bounded));
  rejectSubset(
    'BSB conflicting bounded line name',
    voiceWith(bounded.replace('name="level" min=', 'name="other" min=')),
  );
  add(
    'BSB automation clipped',
    voiceWith(auto).replace('<renderStartTime>0', '<renderStartTime>0.5'),
  );
  const legacyKnob = widget(
    'Knob',
    'knob-1',
    '<objectName>freq</objectName><minimum>220</minimum><maximum>660</maximum><value>0.5</value>',
  );
  const vertical = widget(
    'VSlider',
    'vertical-1',
    '<objectName>level</objectName><value>0.33</value><resolution>0.05</resolution>',
  );
  add(
    'BSB historical knob and slider conversion',
    instrument(builder(legacyKnob + vertical, 'a1 oscili &lt;level&gt;, &lt;freq&gt;')),
  );
  bad(
    'competing BSB parameter lists',
    instrument(builder('', '', '<bsbParameterList/><parameterList/>')),
  );
  rejectSubset('unknown widget family', instrument(builder(widget('Impossible', 'w1', ''), '')));
  const tracks =
    '<trackLayerGroup name="Rows" uniqueId="g"><tracks><track uniqueId="a"/><track uniqueId="b"/></tracks></trackLayerGroup>';
  const scene = (items, extra = '') =>
    replace(
      canonical,
      '  </score>',
      tracks +
        '  </score><clips version="1" launchQuantization="1/4" launchMode="legatoFromClip"><scene id="s" name="Verse" color="#AB1234">' +
        items +
        '</scene>' +
        extra +
        '</clips>',
    );
  const stop = '<stop groupId="g" trackId="b"/>';
  const clip = (item) => '<clip groupId="g" trackId="a" id="c" mode="loop">' + item + '</clip>';
  const phrase =
    '<soundObject type="blue.soundObject.GenericScore"><subjectiveDuration>2</subjectiveDuration><score>i1 0 1 432 0.2</score></soundObject>';
  add(
    'clip and stop in track order',
    scene(stop + clip(phrase), '<scene id="t" name="Break" color="#112233"/>'),
  );
  const slot = { sceneId: 's', groupId: 'g', trackId: 'a' };
  const emptyBin = { ...slot, sceneId: 't' };
  add(
    'scene and clip history leaves Score compilation unchanged',
    scene(stop + clip(phrase), '<scene id="t" name="Break" color="#112233"/>'),
    {
      clipsSteps: [
        { type: 'setLaunchMode', value: 'legatoFromProject' },
        { type: 'setLaunchQuantization', value: 'None' },
        { type: 'updateScene', sceneId: 's', name: 'Chorus & echo', color: '#abc321' },
        { type: 'setClipText', slot, clipId: 'c', text: 'i1 0 1 333 0.1\n; & retained' },
        { type: 'updateClip', slot, clipId: 'c', mode: 'oneShot' },
        { type: 'moveScene', sceneId: 't', beforeSceneId: 's' },
        { type: 'setStop', slot: emptyBin, expected: { kind: 'keep' } },
        { type: 'setStop', slot: emptyBin, expected: { kind: 'stop' } },
        { type: 'clearCell', slot: emptyBin, expected: { kind: 'stop' } },
        { type: 'removeScene', sceneId: 's' },
      ],
    },
  );
  add(
    'fractional duration keeps exact repeat count and typed start',
    scene(stop + clip(phrase.replace('>2</subjectiveDuration>', '>0.1</subjectiveDuration>'))),
    {
      clipsSteps: [
        { place: { sceneId: 's', startBeat: 4.125 } },
        { place: { sceneId: 's', startBeat: 2, durationBeats: 0.3 } },
      ],
    },
  );
  add('looped clip scene pass and touching single placement', scene(stop + clip(phrase)), {
    clipsSteps: [
      { place: { sceneId: 's', startBeat: 4, durationBeats: 4 } },
      { place: { sceneId: 's', clipId: 'c', startBeat: 8, durationBeats: 2 } },
    ],
  });
  const audio =
    '<audioClip><name>Hit</name><audioFile>media/a &amp; b.wav</audioFile><numChannels>2</numChannels><start>0</start><duration>2</duration><fadeInType>Symmetric</fadeInType><backgroundColor>4294967295</backgroundColor><audioTiming version="1" mode="sync" sourceBpm="120" endSeconds="1"/><audioProcessing version="1" gainDb="-6" transpose="2" detune="0.5" reverse="true" channelMode="swap"/></audioClip>';
  add('scene audio excerpt and processing', scene(clip(audio)));
  add(
    'empty nondefault scene collection',
    replace(
      canonical,
      '  </score>',
      '  </score><clips version="1" launchMode="legatoFromProject"/>',
    ),
  );
  bad('scene unknown track', scene(stop.replace('trackId="b"', 'trackId="X"')));
  bad('duplicate scene target', scene(stop + stop));
  bad('invalid scene color', scene('').replace('#AB1234', '#ABC'));
  bad(
    'scene nonzero clip start',
    scene(clip(phrase.replace('<score>', '<startTime>1</startTime><score>'))),
  );
  bad('scene audio missing path', scene(clip(audio.replace('media/a &amp; b.wav', ' '))));
  bad(
    'inconsistent scene audio excerpt',
    scene(clip(audio.replace('sourceBpm="120"', 'sourceBpm="60"'))),
  );
}
