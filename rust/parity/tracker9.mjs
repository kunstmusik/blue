export function trackerCases({ add, canonical, replace }) {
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
  add('tracker scaled grid and tuning', grid(0, true));
  add('tracker negative degree', replace(grid(0, true), 'val="8.3"', 'val="8.-1"'));
  add('tracker raw pitches and tied rows', grid(2, false));
}
