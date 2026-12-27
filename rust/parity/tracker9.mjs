import { readFileSync } from 'node:fs';

export function trackerCases({ add, canonical, replace }) {
  const source = readFileSync(new URL('../fixtures/tracker-freeze.blue', import.meta.url), 'utf8');
  add('tracker freeze source', source);
  const wrapped = replace(
    source,
    '<soundObject type="blue.soundObject.TrackerObject">',
    `<soundObject type="blue.soundObject.FrozenSoundObject">
      <startTime>2</startTime><subjectiveDuration>2</subjectiveDuration>
      <name>F: Test signal</name><numChannels>2</numChannels>
      <frozenWaveFileName>freeze0.wav</frozenWaveFileName>
      <soundObject type="blue.soundObject.TrackerObject">`,
  );
  add('tracker frozen original', replace(wrapped, '</soundLayer>', '</soundObject></soundLayer>'), {
    compile: null,
  });

  const grid = (behavior, frequency) =>
    replace(
      canonical,
      '</soundLayer>',
      `<soundObject type="blue.soundObject.TrackerObject">
      <subjectiveDuration>2</subjectiveDuration><timeBehavior>${behavior}</timeBehavior>
      <stepsPerBeat>2</stepsPerBeat><trackList><steps>4</steps><track>
      <noteTemplate>i &lt;INSTR_ID&gt; &lt;START&gt; &lt;DUR&gt; &lt;tone&gt; &lt;key&gt; &lt;level&gt; &lt;INSTR_NAME&gt;</noteTemplate>
      <instrumentId>3</instrumentId><columns>
      <column><name>tone</name><type>1</type><outputFrequency>${frequency}</outputFrequency>
      <scale><baseFrequency>220</baseFrequency><ratios><ratio>1</ratio><ratio>1.5</ratio></ratios></scale></column>
      <column><name>key</name><type>2</type></column>
      <column><name>level</name><type>4</type><restrictedToInteger>true</restrictedToInteger><rangeMax>7.9</rangeMax></column>
      </columns><trackerNotes>
      <trackerNote><tied>true</tied><field val="8.3"/><field val=""/><field val=""/></trackerNote>
      <trackerNote><field val=""/><field val=""/><field val=""/></trackerNote>
      <trackerNote><off>true</off><field val=""/><field val="77"/><field val=""/></trackerNote>
      <trackerNote><field val=""/><field val="61"/><field val="5"/></trackerNote>
      </trackerNotes></track></trackList></soundObject></soundLayer>`,
    );
  // Entering Z, S and X on a two-degree Blue PCH column gives 8.0,
  // 8.1 and 9.0. Each gain belongs to its note after column reordering.
  const keyboard = replace(
    // A silent voice keeps the render open through OFF. An empty score would
    // otherwise end the file at the last sounding note (1.5 seconds).
    replace(canonical, 'i1 0 2 440 0.2', 'i1 0 2 440 0'),
    '</soundLayer>',
    `<soundObject type="blue.soundObject.TrackerObject">
    <subjectiveDuration>2</subjectiveDuration><timeBehavior>2</timeBehavior>
    <stepsPerBeat>2</stepsPerBeat>
    <trackList><steps>4</steps><track><name>Voices</name><instrumentId>1</instrumentId>
    <noteTemplate>i &lt;INSTR_ID&gt; &lt;START&gt; &lt;DUR&gt; &lt;pitch&gt; &lt;gain&gt;</noteTemplate>
    <columns><column><name>pitch</name><type>1</type><outputFrequency>true</outputFrequency>
    <scale><baseFrequency>220</baseFrequency><ratios><ratio>1</ratio><ratio>1.5</ratio></ratios></scale></column>
    <column><name>gain</name><type>4</type><usingRange>true</usingRange><rangeMin>0</rangeMin><rangeMax>1</rangeMax></column></columns>
    <trackerNotes><trackerNote><field val="8.0"/><field val="0.20"/></trackerNote>
    <trackerNote><field val="8.1"/><field val="0.10"/></trackerNote>
    <trackerNote><field val="9.0"/><field val="0.15"/></trackerNote>
    <trackerNote><off>true</off><field val=""/><field val=""/></trackerNote></trackerNotes>
    </track></trackList>
    </soundObject></soundLayer>`,
  );
  add('tracker keyboard two-degree scale', keyboard);
  add(
    'tracker reordered keyboard columns',
    keyboard
      .replace(
        /(<column><name>pitch<\/name>.*?<\/column>)\s*(<column><name>gain<\/name>.*?<\/column>)/s,
        '$2$1',
      )
      .replaceAll(/(<field val="[^"]*"\/>)(<field val="[^"]*"\/>)/g, '$2$1'),
  );
  add('tracker scaled grid and tuning', grid(0, true));
  add('tracker negative degree', replace(grid(0, true), 'val="8.3"', 'val="8.-1"'));
  add('tracker raw pitches and tied rows', grid(2, false));
}
