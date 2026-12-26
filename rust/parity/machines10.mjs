import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { builder, classic, widget } from './project4.mjs';

export function machineCases({ add, canonical, replace }) {
  // The TS renderer zeroes source starts in-place. Start at zero here so
  // the ordinary no-mutation checks remain active. Native tests use the
  // original, nonzero fixture and verify saved offsets across step edits.
  const patternGroup = readFileSync(
    new URL('../fixtures/pattern-machines.blue', import.meta.url),
    'utf8',
  )
    .split('<score>')[1]
    .split('</score>')[0]
    .replaceAll('<startTime>7', '<startTime>0');
  for (const mode of ['AUDIO', 'BOTH']) {
    const rows = replace(
      canonical,
      '  </score>',
      patternGroup.replaceAll('BOTH', mode) + '  </score>',
    );
    add('controlled Pattern Machine single ' + mode, rows.replaceAll('11001', '1'));
    if (mode === 'AUDIO') {
      const inactive = rows
        .replaceAll('11001', '1')
        .replaceAll(
          '<timeBehavior>2</timeBehavior><outputMode>AUDIO',
          '<timeBehavior>-1</timeBehavior><outputMode>AUDIO',
        );
      assert.equal(inactive.match(/<timeBehavior>-1<\/timeBehavior>/g)?.length, 2);
      add('controlled Pattern Machine single with inactive timing', inactive);
    }
    add('controlled Pattern Machine recurring ' + mode, rows, {
      patternOracle: mode === 'AUDIO' ? 'audio' : undefined,
    });
    if (mode === 'BOTH') {
      const range = rows
        .replace('<renderStartTime>0', '<renderStartTime>3')
        .replace('<renderEndTime>-1', '<renderEndTime>5.25');
      add('controlled Pattern Machine offset', range, { patternOracle: 'offset' });
      add(
        'controlled Pattern Machine early',
        rows
          .replaceAll('11001', '01')
          .replaceAll('i&lt;MACHINE_ID&gt; 0 2', 'i&lt;MACHINE_ID&gt; -0.25 1')
          .replace('<renderEndTime>-1', '<renderEndTime>1'),
      );
      const ordinary = rows.replaceAll('i&lt;MACHINE_ID&gt; 0 2', 'i1 0 2 440 0.1');
      add(
        'controlled Pattern Machine ordinary',
        ordinary.replaceAll(
          '<timeBehavior>2</timeBehavior><outputMode>',
          '<timeBehavior>3</timeBehavior><outputMode>',
        ),
      );
      add(
        'controlled Pattern Machine ranged',
        ordinary
          .replace('<renderStartTime>0', '<renderStartTime>1.25')
          .replace('<renderEndTime>-1', '<renderEndTime>2.5'),
      );
      add(
        'controlled Pattern Machine bare',
        rows.replace(
          /<instrument type="blue.orchestra.BlueSynthBuilder">[\s\S]*?<\/instrument>/,
          builder('', 'aTone poscil 0.1, 330\nouts aTone, aTone', ''),
        ),
      );
    }
  }
  const slider = widget(
    'HSlider',
    'machine-slider',
    '<objectName>level</objectName><automationAllowed>true</automationAllowed><value>0.25</value>',
  );
  const instrument = builder(
    slider,
    'aTone poscil 0.1, 330\naOut Gain aTone, &lt;level&gt;\nouts aOut, aOut',
    `<opcodeList>${classic}</opcodeList>
<parameterList><parameter name="level" uniqueId="machine-level" min="0" max="1" value="0.25" automationEnabled="true">
<line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="0.5" y="1"/><linePoint x="1" y="0"/></line>
</parameter></parameterList>`,
  );
  const voice = (start, legacy = false) =>
    `<soundObject type="blue.soundObject.${legacy ? 'Sound' : 'Machine'}">
<startTime type="BEATS"><csoundBeats>${start}</csoundBeats></startTime>
<subjectiveDuration type="BEATS"><csoundBeats>2</csoundBeats></subjectiveDuration>
${legacy ? '' : '<outputMode>AUDIO</outputMode><scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText/><commandLine/></scoreGeneration><comment/>'}${instrument}</soundObject>`;
  const silent = replace(canonical, 'i1 0 2 440 0.2', 'i1 0 2 440 0');
  const place = (voices) => replace(silent, '</soundLayer>', voices + '</soundLayer>');
  add('automated Machine tone', place(voice(0)));
  for (const mode of ['-1', 'NOT_SUPPORTED']) {
    const timing = `<timeBehavior>${mode}</timeBehavior><repeatPoint>1.25</repeatPoint>`;
    add(
      `Legacy Sound retains inactive timing ${mode}`,
      place(voice(0, true).replace('<instrument ', timing + '<instrument ')),
    );
    add(
      `Audio Machine retains inactive timing ${mode}`,
      place(voice(0).replace('<outputMode>', timing + '<outputMode>')),
    );
  }
  add('repeated automated Machine', place(voice(0) + voice(1)));
  add(
    'clipped automated Machine',
    place(voice(1))
      .replace('<renderStartTime>0', '<renderStartTime>1.25')
      .replace('<renderEndTime>-1', '<renderEndTime>2.5'),
  );
  add('migrated automated Sound', place(voice(0, true)));
  const fixed = voice(2).replace('automationEnabled="true"', 'automationEnabled="false"');
  add('fixed Machine after timeline start', place(fixed));
  const assigned = instrument
    .replace('machine-level', 'private:1')
    .replace('asig * kgain', 'asig * kgain * 0.25');
  add(
    'private control after assigned voice and opcode conflict',
    replace(
      place(voice(1)),
      '</arrangement>',
      `<instrumentAssignment arrangementId="4" isEnabled="true">${assigned}</instrumentAssignment></arrangement>`,
    ),
  );
  add(
    'private template ID also resembles compiled slot',
    place(voice(0).replace('machine-level', 'private:0')),
  );
  add(
    'decimal Machine selection',
    place(voice(0.2))
      .replace('<renderStartTime>0', '<renderStartTime>0.9')
      .replace('<renderEndTime>-1', '<renderEndTime>1.7'),
  );
  add(
    'delayed exponential Machine',
    place(voice(1).replace('name="level" uniqueId=', 'curve="EXPONENTIAL" name="level" uniqueId=')),
  );
  add(
    'delayed stepped Machine',
    place(
      voice(1)
        .replace('automationEnabled="true"', 'bdresolution="0.1" automationEnabled="true"')
        .replace('x="0" y="0"', 'x="0" y="0.3"'),
    ),
  );
  // Both output: self notes read the private controls, the score text the
  // authored values.
  const both = (start, notes) =>
    voice(start)
      .replace('<outputMode>AUDIO', '<outputMode>BOTH')
      .replace('<noteText/>', `<noteText>${notes}</noteText>`);
  const pair = '&lt;MACHINE_ID&gt; 0 1';
  add('Both Machine with automated control', place(both(0, `i${pair}\ni&lt;MACHINE_ID&gt; 1 1`)));
  add(
    'delayed Both Machine with automated and fixed voices',
    place(
      both(1, `i&lt;MACHINE_ID&gt; 0.5 1\ni1 0 1 440 &lt;level&gt;`) +
        both(3, `i${pair}`).replace('automationEnabled="true"', 'automationEnabled="false"'),
    ),
  );
  add(
    'clipped Both Machine',
    place(both(0, `i${pair}\ni&lt;MACHINE_ID&gt; 1 1`)).replace(
      '<renderEndTime>-1',
      '<renderEndTime>1.5',
    ),
  );
  add(
    'Both Machine note already sounding at the render start',
    place(both(0, `i&lt;MACHINE_ID&gt; 0 2`)).replace('<renderStartTime>0', '<renderStartTime>0.5'),
  );
  // Self notes are cut to the render range whether or not anything is automated.
  const fixedBoth = (start, notes) =>
    both(start, notes).replace('automationEnabled="true"', 'automationEnabled="false"');
  const ranged = (xml) =>
    xml
      .replace('<renderStartTime>0', '<renderStartTime>0.5')
      .replace('<renderEndTime>-1', '<renderEndTime>1.5');
  const cut = fixedBoth(0, `i&lt;MACHINE_ID&gt; 0 2\ni&lt;MACHINE_ID&gt; 1 1`);
  add('unautomated Both Machine cut by the render range', ranged(place(cut)));
  const shift =
    '<noteProcessorChain><noteProcessor type="blue.noteProcessor.AddProcessor"><pfield>2</pfield><value>0.25</value></noteProcessor></noteProcessorChain>';
  add(
    'unautomated Both Machine under a layer NoteProcessor',
    ranged(place(cut)).replace(/<noteProcessorChain\/>(?=[\s\S]*?<\/soundLayer>)/, shift),
  );
  const plain = builder('', 'aTone poscil 0.1, 330\nouts aTone, aTone', '');
  const bare = both(0, `i&lt;MACHINE_ID&gt; 0 2\ni&lt;MACHINE_ID&gt; 1 1`).replace(
    instrument,
    plain,
  );
  assert.ok(bare.includes(plain));
  add('Both Machine without controls cut by the render range', ranged(place(bare)));
  const definition = cut.replace(
    'type="blue.soundObject.Machine"',
    'type="blue.soundObject.Machine" objRefId="7"',
  );
  const instance = `<soundObject type="blue.soundObject.Instance">
<startTime type="BEATS"><csoundBeats>0</csoundBeats></startTime>
<subjectiveDuration type="BEATS"><csoundBeats>2</csoundBeats></subjectiveDuration>
<soundObjectReference soundObjectLibraryID="7"/></soundObject>`;
  add(
    'unautomated Both Machine instance',
    ranged(place(instance)).replace(
      '<soundObjectLibrary/>',
      `<soundObjectLibrary>${definition}</soundObjectLibrary>`,
    ),
  );
  add(
    'Both Machine with no note in the render range',
    place(
      fixedBoth(0, 'i&lt;MACHINE_ID&gt; 0 1')
        .replace('<csoundBeats>2', '<csoundBeats>4')
        .replace('<outputMode>', '<timeBehavior>2</timeBehavior><outputMode>'),
    ).replace('<renderStartTime>0', '<renderStartTime>2'),
  );

  // Both notes of a cycle share a private instrument. Preserve fractional
  // p1 while allocating new numbers after every sibling's initial reservation.
  const repeat = (mode, notes) =>
    both(0, notes)
      .replace('<csoundBeats>2', '<csoundBeats>4.5')
      .replace('<outputMode>', `<timeBehavior>${mode}</timeBehavior><outputMode>`);
  const dual = 'i&lt;MACHINE_ID&gt;.1 0 1\ni&lt;MACHINE_ID&gt;.2 1 1\ni1 0.25 0.5 440 0.1';
  for (const [name, mode] of [
    ['Repeat', 3],
    ['Classic', 1],
  ]) {
    const repeated = repeat(mode, dual);
    add(`Both Machine ${name} independent cycles`, place(repeated));
    add(
      `Both Machine ${name} partial and skipped cycles`,
      place(repeated)
        .replace('<renderStartTime>0', '<renderStartTime>2.25')
        .replace('<renderEndTime>-1', '<renderEndTime>4.25'),
    );
    add(
      `Both Machine ${name} short period with overlapping tails`,
      place(repeated.replace('<outputMode>', '<repeatPoint>1.5</repeatPoint><outputMode>')),
    );
  }
  add(
    'Both Machine Repeat numeric target is not a private occurrence',
    place(repeat(3, 'i&lt;MACHINE_ID&gt; 0 1\ni2.7 0.25 0.25')),
  );
  add(
    'Both Machine Repeat numeric target cannot retain a clipped voice',
    place(repeat(3, 'i&lt;MACHINE_ID&gt; 0.5 0.5\ni2.7 0 0.25')).replace(
      '<renderEndTime>-1',
      '<renderEndTime>0.25',
    ),
  );
  add(
    'Both Machine Repeat fractional placement and rebasing',
    place(
      repeat(3, 'i&lt;MACHINE_ID&gt; 0.1 0.9').replace('<csoundBeats>0', '<csoundBeats>0.2'),
    ).replace('<renderStartTime>0', '<renderStartTime>0.15'),
  );
  add(
    'Both Machine Repeat bare sibling reserves each cycle before controlled sibling',
    place(repeat(3, dual).replace(instrument, plain) + repeat(3, dual)),
  );
  add(
    'Both Machine Repeat follows a bare Audio Machine in registration order',
    place(voice(0).replace(instrument, plain) + repeat(3, dual)),
  );
  const mixed = (text) =>
    place(
      `<soundObject type="blue.soundObject.PolyObject">
<startTime>0</startTime><subjectiveDuration>2</subjectiveDuration><timeBehavior>3</timeBehavior>
<soundLayer>${both(0, text).replace('<outputMode>', '<timeBehavior>2</timeBehavior><outputMode>')}${voice(0).replace(instrument, plain)}</soundLayer>
</soundObject>`,
    );
  add('Both Machine Repeat ordinary score beside active audio', mixed('i1 0 2 440 0.1'));
  add('Both Machine Repeat empty score beside active audio', mixed(''));
  add('Both Machine Repeat empty source', place(repeat(3, '')));
  add(
    'Both Machine Repeat beside a copy and two linked voices',
    place(
      repeat(3, dual) + cut + instance + instance.replace('<csoundBeats>0', '<csoundBeats>1'),
    ).replace('<soundObjectLibrary/>', `<soundObjectLibrary>${definition}</soundObjectLibrary>`),
  );

  // A parent that sends the notes elsewhere takes them out of the voice.
  const retarget =
    '<noteProcessorChain><noteProcessor type="blue.noteProcessor.EqualsProcessor"><pfield>1</pfield><value>1</value></noteProcessor></noteProcessorChain>';
  add(
    'Both Machine notes retargeted by a layer processor',
    ranged(
      place(fixedBoth(0, `i&lt;MACHINE_ID&gt; 0 2 440 0\ni&lt;MACHINE_ID&gt; 1 1 440 0`)),
    ).replace(/<noteProcessorChain\/>(?=[\s\S]*?<\/soundLayer>)/, retarget),
  );
  // Notes that ring past their placement outlast it for a later render start.
  const ringing = fixedBoth(0, 'i&lt;MACHINE_ID&gt; 0 4').replace(
    '<outputMode>',
    '<timeBehavior>2</timeBehavior><outputMode>',
  );
  const late = (xml) => xml.replace('<renderStartTime>0', '<renderStartTime>2');
  add('Both Machine ringing past its placement', late(place(ringing)));
  add(
    'Both Machine ringing through a PolyObject',
    late(
      place(`<soundObject type="blue.soundObject.PolyObject">
<startTime type="BEATS"><csoundBeats>0</csoundBeats></startTime>
<subjectiveDuration type="BEATS"><csoundBeats>2</csoundBeats></subjectiveDuration>
<timeBehavior>2</timeBehavior><soundLayer>${ringing}</soundLayer></soundObject>`),
    ),
  );
  add(
    'Both Machine ringing through an Instance',
    late(
      place(
        instance.replace(
          '<soundObjectReference',
          '<timeBehavior>2</timeBehavior><soundObjectReference',
        ),
      ),
    ).replace(
      '<soundObjectLibrary/>',
      `<soundObjectLibrary>${ringing.replace(
        'type="blue.soundObject.Machine"',
        'type="blue.soundObject.Machine" objRefId="7"',
      )}</soundObjectLibrary>`,
    ),
  );

  // An Instance or transformed PolyObject generates its whole source before
  // normalizing, so earlier siblings still set the origin.
  const object = (type, start, body, behavior = 2) =>
    `<soundObject type="blue.soundObject.${type}">
<startTime type="BEATS"><csoundBeats>${start}</csoundBeats></startTime>
<subjectiveDuration type="BEATS"><csoundBeats>2</csoundBeats></subjectiveDuration>
<timeBehavior>${behavior}</timeBehavior>${body}</soundObject>`;
  const phrase = object('GenericScore', 0, '<score>i1 0 1 440 0</score>').replace(
    '<csoundBeats>2',
    '<csoundBeats>1',
  );
  const tail = ringing
    .replace('<csoundBeats>0', '<csoundBeats>1')
    .replace('<csoundBeats>2', '<csoundBeats>1');
  const group = (behavior) =>
    object('PolyObject', 0, `<soundLayer>${phrase}${tail}</soundLayer>`, behavior);
  const linked = place(
    object('Instance', 0, '<soundObjectReference soundObjectLibraryID="8"/>'),
  ).replace(
    '<soundObjectLibrary/>',
    `<soundObjectLibrary>${group(2).replace('PolyObject"', 'PolyObject" objRefId="8"')}</soundObjectLibrary>`,
  );
  const from = (xml, beat) => xml.replace('<renderStartTime>0', `<renderStartTime>${beat}`);
  add('Both Machine in an Instance after its placement', from(linked, 2));
  add('Both Machine in an Instance with the render inside it', from(linked, 0.5));
  // Without controls: a scaled placement's unused curve points are another matter.
  const scaled = group(0).replace(
    tail,
    tail.replace(
      tail.slice(tail.indexOf('<instrument '), tail.indexOf('</instrument>') + 13),
      plain,
    ),
  );
  const spaced = scaled.replace('i&lt;MACHINE_ID&gt; 0 4', 'i&lt;MACHINE_ID&gt; 0 10');
  assert.ok(spaced !== scaled && scaled.includes(plain));
  // Its sibling ends before the render starts but still sets the scale.
  const long = spaced.replace('i1 0 1 440 0', 'i1 0 20 440 0');
  add('Both Machine in a scaled PolyObject', from(place(long), 1));
  // Audio beside it is still cut to the render range and keeps sounding.
  const audio = voice(0).replace(
    instrument,
    builder('', 'aTone poscil 0.1, 220\nouts aTone, aTone', ''),
  );
  const beside = object(
    'PolyObject',
    0,
    `<soundLayer>${bare.replace('0 2\ni', '0 1\ni')}${audio}</soundLayer>`,
    0,
  );
  add('Both Machine beside an Audio Machine in a scaled PolyObject', ranged(place(beside)));
  // A processor above the group can still move a later note into the range.
  const later = scaled.replace('i&lt;MACHINE_ID&gt; 0 4', 'i&lt;MACHINE_ID&gt; 0.5 4');
  const back =
    '<noteProcessorChain><noteProcessor type="blue.noteProcessor.AddProcessor"><pfield>2</pfield><value>-0.5</value></noteProcessor></noteProcessorChain>';
  add(
    'Both Machine moved into the range above a scaled PolyObject',
    place(later)
      .replace('<renderEndTime>-1', '<renderEndTime>0.5')
      .replace(
        /<noteProcessorChain\/>(?=(?:(?!<noteProcessorChain\/>)[\s\S])*<\/soundLayer>)/,
        back,
      ),
  );

  const mixer = silent.replace('<enabled>false', '<enabled>true');
  const routed = voice(0).replace('outs aOut, aOut', 'blueMixerOut aOut, aOut');
  add(
    'master before private Machine controls',
    replace(mixer, '</soundLayer>', routed + '</soundLayer>'),
  );
  const channel = mixer
    .match(/<channel>[\s\S]*?<\/channel>/)[0]
    .replace('<channel>', '<channel association="left">')
    .replace('Master', 'Lead')
    .replaceAll('fixture-master', 'machine-source');
  add(
    'private Machine uses Track mixer channel',
    replace(
      mixer.replace(
        /<channelList [^>]*?\/>/,
        (s) => s.slice(0, -2) + '>' + channel + '</channelList>',
      ),
      '  </score>',
      '<trackLayerGroup uniqueId="group"><tracks><track uniqueId="left">' +
        routed +
        '</track></tracks></trackLayerGroup>  </score>',
    ),
  );
  const line =
    '<soundObject type="blue.soundObject.LineObject"><startTime>1</startTime><subjectiveDuration>1</subjectiveDuration>' +
    '<line name="control" min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></line></soundObject>';
  add('control line and deferred private voice order', place(voice(0) + line));
}

// Electron Audio shifts a repeated template's unsliced range by one beat.
// Pin the live discrepancy, then use the same instrument with a single
// full-span self note to compare every CSD and binding against authored times.
export function patternMachineReference(scenario, project, load, compile) {
  // Only the two tagged discrepancies use equivalent reference renders.
  // All other cases, including ordinary p1s and negative local p2, run
  // unmodified through the common TypeScript oracle.
  if (scenario === 'offset') {
    const reference = compile(project);
    const xml = project.saveToString();
    // In [3,5.25), TS drops both beat-four triggers. Place the surviving
    // sources directly at beat four to compare full profiles and bindings.
    const voices = xml.match(
      /<soundObject type="blue.soundObject.Machine">[\s\S]*?<\/soundObject>/g,
    );
    assert.equal(voices.length, 2);
    const placed = voices.map((v) => v.replace('<csoundBeats>0', '<csoundBeats>4')).join('');
    const direct = compile(
      load(
        xml
          .replace(/<patternsLayerGroup[\s\S]*?<\/patternsLayerGroup>/, '')
          .replace('</soundLayer>', placed + '</soundLayer>'),
      ),
    );
    for (const method of ['toCSD', 'toDiskCSD', 'realtimePlayback']) {
      const lines = (pair) => (pair[method].csdText ?? pair[method]).match(/^i[2-4]\t.*/gm);
      assert.deepEqual(lines(reference), ['i2\t2.25\t0.1']);
      assert.deepEqual(lines(direct), ['i2\t1.0\t1.25', 'i3\t1.0\t1.25', 'i4\t2.25\t0.1']);
    }
    return direct;
  }
  assert.equal(scenario, 'audio');
  const audio = compile(project);
  const xml = project.saveToString();
  const both = compile(load(xml.replaceAll('<outputMode>AUDIO', '<outputMode>BOTH')));
  for (const method of ['toCSD', 'toDiskCSD', 'realtimePlayback']) {
    const lines = (pair) => (pair[method].csdText ?? pair[method]).match(/^i[2-7]\t.*/gm);
    assert.deepEqual(lines(audio), [
      'i2\t0.0\t2',
      'i4\t0.0\t3',
      'i5\t3.0\t3',
      'i3\t0.0\t2',
      'i6\t0.0\t3',
      'i7\t3.0\t3',
    ]);
    assert.deepEqual(lines(both), [
      'i2\t0.0\t2',
      'i4\t1.0\t2',
      'i5\t4.0\t2',
      'i3\t0.0\t2',
      'i6\t1.0\t2',
      'i7\t4.0\t2',
    ]);
  }
  return both;
}
