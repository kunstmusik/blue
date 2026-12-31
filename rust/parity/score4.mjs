import { readFileSync } from 'node:fs';
import { jmaskCases } from './jmask.mjs';

// Small authored cases probe independent stages of placement and generation.
export function scoreCases({ add, canonical, replace, rejectSubset }) {
  const object = (kind, fields = '', attrs = '') =>
    `<soundObject type="blue.soundObject.${kind}"${attrs}>${fields}</soundObject>`;
  const phrase = (start, pitch) =>
    object(
      'GenericScore',
      `<startTime>${start}</startTime><subjectiveDuration>1</subjectiveDuration><score>i1 0 1 ${pitch} 0.1</score>`,
    );
  const place = (body) => replace(canonical, '</soundLayer>', body + '</soundLayer>');
  const layer = (body, flags = '') => `<soundLayer name="two"${flags}>${body}</soundLayer>`;
  const extra = (body) => replace(canonical, '</soundLayer>', '</soundLayer>' + body);
  const group = (body) => replace(canonical, '  </score>', body + '  </score>');
  // Keep the suite's editable GenericScore as the first layer. The Track
  // resolves its own runtime number alongside the existing assignment.
  const track = readFileSync(
    new URL('../fixtures/scheduled-track-piano.blue', import.meta.url),
    'utf8',
  )
    .split('<score>')[1]
    .split('</score>')[0];
  add('scheduled Track ordinary Piano Roll', group(track));
  const chain = (kind, v) =>
    `<noteProcessorChain><noteProcessor type="blue.noteProcessor.${kind}Processor"><pfield>4</pfield><value>${v}</value></noteProcessor></noteProcessorChain>`;
  const params =
    '<parameterId>Zed</parameterId><parameterId>alpha</parameterId><parameterId>ALPHA</parameterId>';
  add(
    'layer automation sorted and selected',
    place(params).replace('automationSelectedIndex="-1"', 'automationSelectedIndex="1"'),
  );
  add('layer automation absent selection', extra(layer(params)));
  add('layer automation clamped selection', extra(layer(params, ' automationSelectedIndex="42"')));
  add('layer automation empty clamped', extra(layer('', ' automationSelectedIndex="0"')));
  add(
    'track automation',
    group(
      '<trackLayerGroup uniqueId="group"><tracks><track uniqueId="left">' +
        params +
        '</track></tracks></trackLayerGroup>',
    ),
  );
  for (const [reason, fields] of [
    ['duplicate', params + '<parameterId>alpha</parameterId>'],
    ['blank', '<parameterId> </parameterId>'],
  ]) {
    add('layer automation invalid ' + reason, place(fields), { reject: true });
  }
  add(
    'empty arrangement',
    replace(canonical, /<arrangement>[\s\S]*?<\/arrangement>/, '<arrangement/>'),
  );
  const nested = object(
    'PolyObject',
    '<startTime>1</startTime><subjectiveDuration>6</subjectiveDuration>' +
      layer(phrase(2, 200) + phrase(0, 100)) +
      layer(phrase(0, 400), ' muted="true"'),
  );
  const both = object(
    'Machine',
    `<startTime>0.25</startTime><subjectiveDuration>2</subjectiveDuration><timeBehavior>2</timeBehavior>
<outputMode>BOTH</outputMode><scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT">
<code/><noteText>i&lt;MACHINE_ID&gt; 0 1.75
i1 0.5 0.5 660 0.1</noteText><commandLine/></scoreGeneration><comment/>
<instrument type="blue.orchestra.BlueSynthBuilder"><name>Parent cycles</name>
<instrumentText>kAmp = &lt;level&gt; * &lt;gain&gt;</instrumentText><graphicInterface/>
<parameterList>
<parameter uniqueId="gain" name="gain" min="0" max="1" value="0.2"/>
<parameter uniqueId="level" name="level" min="0" max="1" value="0.25" automationEnabled="true">
<line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></line>
</parameter></parameterList></instrument>`,
  );
  for (const [name, mode] of [
    ['Repeat', 3],
    ['Classic', 1],
  ]) {
    const parent = object(
      'PolyObject',
      `<startTime>1</startTime><subjectiveDuration>5</subjectiveDuration><timeBehavior>${mode}</timeBehavior>` +
        layer(both),
    );
    add(`Both Machine ${name} on parent`, place(parent));
    add(
      `Both Machine ${name} on clipped parent`,
      place(parent)
        .replace('<renderStartTime>0', '<renderStartTime>3.5')
        .replace('<renderEndTime>-1', '<renderEndTime>4.75'),
    );
  }
  const withMutedAudio = object(
    'PolyObject',
    '<startTime>1</startTime><subjectiveDuration>5</subjectiveDuration><timeBehavior>3</timeBehavior>' +
      layer(both + phrase(2, 200)) +
      layer(both.replace('<outputMode>BOTH', '<outputMode>AUDIO'), ' muted="true"'),
  );
  add(
    'Both Machine Repeat muted audio cannot shorten parent period',
    place(withMutedAudio).replace('<renderStartTime>0', '<renderStartTime>4'),
  );
  add(
    'Both Machine Repeat empty AudioFile cannot shorten parent period',
    place(
      object(
        'PolyObject',
        '<startTime>1</startTime><subjectiveDuration>5</subjectiveDuration><timeBehavior>3</timeBehavior>' +
          layer(both + phrase(2, 200) + object('AudioFile', '<soundFileName/><csoundPostCode/>')),
      ),
    ).replace('<renderStartTime>0', '<renderStartTime>4'),
  );
  add('nested scale and chronological placement', place(nested));
  add(
    'nested bounded render',
    place(nested)
      .replace('<renderStartTime>0', '<renderStartTime>1.5')
      .replace('<renderEndTime>-1', '<renderEndTime>4'),
  );
  add('multiple layers', extra(layer(phrase(2, 512)) + layer(phrase(0, 256))));
  add('solo across groups', group(object('PolyObject', layer(phrase(0, 123), ' solo="true"'))));
  add(
    'muted solo and empty layer',
    extra(layer(phrase(2, 321), ' muted="true" solo="true"') + layer('')),
  );
  add('comments', place(object('Comment', '<commentText>  A &amp; B  </commentText>')));
  const linked = (id, at) =>
    object(
      'Instance',
      `<startTime>${at}</startTime><soundObjectReference soundObjectLibraryID="${id}"/>`,
    );
  const lib = (xml, items) =>
    replace(xml, '<soundObjectLibrary/>', '<soundObjectLibrary>' + items + '</soundObjectLibrary>');
  const shared = object('GenericScore', '<score>i1 1 2 331 0.2</score>', ' objRefId="lib_7"');
  add(
    'shared normalized library placements',
    lib(place(linked('lib_7', 1) + linked('lib_7', 4)), shared),
  );
  add('reserved and generated library identities', lib(canonical, shared + phrase(1, 440)));
  rejectSubset('duplicate score library ID', lib(canonical, shared + shared));
  rejectSubset('dangling instance', place(linked('no-such-entry', 0)));
  rejectSubset(
    'recursive library reference',
    lib(canonical, linked('self', 0).replace('<soundObject ', '<soundObject objRefId="self" ')),
  );
  const processed = extra(
    layer(
      chain('Multiply', 2) +
        object('GenericScore', chain('Add', 12) + '<score>i1 0 2 200 0.125</score>'),
    ),
  );
  add(
    'object layer group and score processors',
    processed
      .replace('<noteProcessorChain/>', chain('Add', 3))
      .replace('<noteProcessorChain/>', chain('Inversion', 400))
      .replace(
        '<noteProcessorChainMap/>',
        '<noteProcessorChainMap><npc name="Test">' +
          chain('Equals', 10) +
          '</npc></noteProcessorChainMap>',
      ),
  );
  const pattern = object(
    'PatternObject',
    '<beats>2</beats><subDivisions>2</subDivisions><patterns><pattern><patternScore>i1 0 0.25 222 0.1</patternScore><values>1010</values><solo>true</solo></pattern><pattern><patternScore>i1 0 1 888 0.2</patternScore><values>1111</values></pattern></patterns>',
  );
  add('pattern grid solo and repeat', place(pattern));
  rejectSubset('malformed pattern row', place(pattern.replace('1010', '1x10')));
  const piano = object(
    'PianoRoll',
    '<transposition>1</transposition><fieldDef name="AMP" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/><pianoNote><scaleDegree>11</scaleDegree><start>2</start><field name="AMP" val="0.3"/></pianoNote><pianoNote><scaleDegree>3</scaleDegree><field name="AMP" val="0.2"/></pianoNote>',
  );
  add('piano roll frequency fields', place(piano));
  add(
    'piano roll MIDI pitch',
    place(
      piano.replace(
        '<transposition>',
        '<pchGenerationMethod>2</pchGenerationMethod><transposition>',
      ),
    ),
  );
  const tracks = `<trackLayerGroup name="Test" uniqueId="group"><tracks><track uniqueId="left">${phrase(1, 123)}</track><track muted="true" uniqueId="right">${phrase(2, 234)}</track></tracks></trackLayerGroup>`;
  const clip =
    '<audioClip><audioFile>media/room.wav</audioFile><numChannels>2</numChannels><audioDuration>3</audioDuration><start>1</start><duration>2</duration></audioClip>';
  add(
    'interleaved muted audio clip',
    group(tracks.replace('uniqueId="right">', 'uniqueId="right">' + clip)),
    { timeline: true },
  );
  add('event track mute', group(tracks));
  add(
    'solo track render offset',
    group(tracks.replace('uniqueId="left"', 'uniqueId="left" solo="true"')).replace(
      '<renderStartTime>0',
      '<renderStartTime>0.5',
    ),
  );
  add(
    'audio reference metadata',
    place(object('AudioFile', '<soundFileName>media/A &amp; B.wav</soundFileName>')),
    { requiresHost: true },
  );
  const param = (kind, fields) =>
    `<parameter name="value"><generator type="blue.soundObject.jmask.${kind}">${fields}</generator></parameter>`;
  const constant = (v) => param('Constant', `<value>${v}</value>`);
  const seeded = object(
    'JMask',
    '<seedUsed>true</seedUsed><seed>-327</seed><generationMode>2</generationMode><field>' +
      constant(1) +
      constant(0.5) +
      constant(0.25) +
      param('Random', '<min>200</min><max>500</max>') +
      constant(0.2) +
      '</field>',
  );
  jmaskCases({ add, place, seeded, param, rejectSubset });
  add('JMask default constants', place(object('JMask')));
  add('JMask seeded uniform', place(seeded));
  rejectSubset(
    'JMask unexpected generator',
    place(seeded.replace('jmask.Random', 'jmask.Unknown')),
  );
  const repeated = `<patternsLayerGroup name="Parts"><patternBeatsLength>2</patternBeatsLength><patternLayers><patternLayer name="Arp">${phrase(0, 480)}<patternData>1011</patternData></patternLayer><patternLayer muted="true"><patternData>1</patternData></patternLayer></patternLayers>${chain('Multiply', 2)}</patternsLayerGroup>`;
  add('pattern layer repeated source and processor', group(repeated), { timeline: true });
  add(
    'pattern layer solo render window',
    group(repeated.replace('name="Arp"', 'name="Arp" solo="true"'))
      .replace('<renderStartTime>0', '<renderStartTime>2.25')
      .replace('<renderEndTime>-1', '<renderEndTime>5'),
  );
  add(
    'pattern shared instance over two blocks',
    lib(
      group(
        repeated.replace(phrase(0, 480), linked('lib_7', 0)).replace('1011', '10000000000000001'),
      ),
      shared,
    ),
  );
  rejectSubset('non-binary pattern layers', group(repeated.replace('1011', '10x1')));
  const scripts =
    object(
      'JavaScriptObject',
      '<javaScriptCode>  score = "i1 0 2";  </javaScriptCode>',
      ' onLoadProcessable="true"',
    ) +
    object('PythonObject', '<pythonCode>score = "i1 0 3"&#10;</pythonCode>') +
    object('ClojureObject', '<clojureCode>; retained</clojureCode>') +
    object(
      'External',
      '<text>a &amp; b</text><commandLine>score-tool</commandLine><syntaxType>Text</syntaxType>',
    );
  add('script metadata without runtime', place(scripts), { requiresHost: true });
  add(
    'muted script sources',
    extra(
      layer(
        scripts.replace('onLoadProcessable="true"', 'onLoadProcessable="false"'),
        ' muted="true"',
      ),
    ),
  );
  rejectSubset(
    'invalid script flag',
    place(scripts.replace('onLoadProcessable="true"', 'onLoadProcessable="yes"')),
  );
  const processor = (name, body) =>
    `<noteProcessor type="blue.noteProcessor.${name}Processor">${body}</noteProcessor>`;
  const effect = (proc) =>
    place(
      object(
        'GenericScore',
        '<noteProcessorChain>' +
          proc +
          '</noteProcessorChain><score>i1 1 1 8.05 0.1&#10;i1 0 0.5 8.09 0.2&#10;i1 2 0.25 9.01 0.2</score>',
      ),
    );

  add(
    'rotated event order and retrograde',
    effect(processor('Rotate', '<noteIndex>-1</noteIndex>') + processor('Retrograde', '')),
  );
  add('sublist event normalization', effect(processor('SubList', '<start>2</start><end>3</end>')));
  add(
    'pitch class transposition and inversion',
    effect(
      processor('PchAdd', '<pfield>4</pfield><value>4</value>') +
        processor('PchInversion', '<pfield>4</pfield><value>8.09</value>'),
    ),
  );
  const positioned = (start, duration, fields = '') =>
    place(object('GenericScore', start + duration + fields + '<score>i1 0 1 512 0.3</score>'));
  const bbt = '<startTime type="BBT"><bar>2</bar><beat>1</beat><ticks>480</ticks></startTime>';
  const span =
    '<subjectiveDuration type="BBST"><bars>0</bars><beats>1</beats><sixteenth>2</sixteenth><ticks>0</ticks></subjectiveDuration>';
  add(
    'mixed BBT and BBST placement',
    positioned(bbt, span)
      .replace('<numBeats>4', '<numBeats>7')
      .replace('<beatLength>4', '<beatLength>8'),
    { timeline: true },
  );
  add(
    'BBF pattern-length repeat',
    positioned(
      '<startTime type="BBF"><bar>1</bar><beat>2</beat><fraction>50</fraction></startTime>',
      span,
      '<timeBehavior>3</timeBehavior><repeatPoint type="SECONDS"><totalSeconds>0.75</totalSeconds></repeatPoint>',
    ),
  );
  const frames = '<startTime type="FRAME"><frameNumber>24000</frameNumber></startTime>';
  const seconds =
    '<subjectiveDuration type="SECONDS"><totalSeconds>0.5</totalSeconds></subjectiveDuration>';
  add(
    'frame position with project sample rate',
    positioned(frames, seconds).replace('<sampleRate>44100', '<sampleRate>48000'),
    { timeline: true },
  );
  add(
    'clock position under enabled tempo',
    positioned(
      '<startTime type="TIME"><hours>0</hours><minutes>0</minutes><seconds>1</seconds><milliseconds>250</milliseconds></startTime>',
      seconds,
    )
      .replace('<tempoMap>\n        <enabled>false', '<tempoMap>\n        <enabled>true')
      .replace('tempo="60" curve="CONSTANT"', 'tempo="120" curve="CONSTANT"'),
    { timeline: true },
  );
  add(
    'frame duration and time aliases',
    positioned(
      bbt.replaceAll('startTime', 'startTimePosition'),
      '<subjectiveDurationTD type="DurationFrames"><frameCount>44100</frameCount></subjectiveDurationTD>',
    ),
  );
  rejectSubset('negative typed duration', positioned(frames, seconds.replace('0.5', '-1')));
  rejectSubset(
    'conflicting typed and beat positions',
    positioned(
      frames + '<startTimePosition type="BEATS"><csoundBeats>1</csoundBeats></startTimePosition>',
      seconds,
    ),
  );
  const namedFields = object(
    'PianoRoll',
    '<noteTemplate>i &lt;INSTR_ID&gt; &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;DYN&gt; &lt;PAN&gt;</noteTemplate>' +
      '<pchGenerationMethod>1</pchGenerationMethod><snapValueEnum>EIGHTH_TRIPLET</snapValueEnum><secondaryTimeDisplay>SMPTE</secondaryTimeDisplay>' +
      '<fieldDef name="DYN" fieldType="DISCRETE" min="0" max="127" default="90"/><fieldDef name="PAN" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/>' +
      '<pianoNote><scaleDegree>4</scaleDegree><field name="PAN" val="0.9"/><field name="DYN" val="83.5"/></pianoNote><pianoNote><start>1</start></pianoNote>',
  );
  add('ordered, rounded and defaulted piano fields', place(namedFields));
  rejectSubset(
    'undeclared piano field',
    place(namedFields.replace('field name="PAN"', 'field name="MISSING"')),
  );
  add(
    'historical index resolves to generated library identity',
    lib(place(linked('1', 1)), shared + phrase(0, 415)),
  );
  add(
    'nested forward library reference',
    lib(
      place(linked('lead', 0)),
      linked('lib_7', 1).replace('<soundObject ', '<soundObject objRefId="lead" ') + shared,
    ),
  );
  add('null instance remains silent', place(linked('null', 0)));
  rejectSubset(
    'library index conflicts with explicit identity',
    lib(canonical, shared.replace('lib_7', '1') + phrase(0, 500)),
  );
}
