export function lineCases({ add, canonical, replace }) {
  const line = (name, value = 1) =>
    `<line name="${name}" min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="0.25" y="${value}"/><linePoint x="0.25" y="0.5"/><linePoint x="1" y="0"/></line>`;
  const object = (start, lines) =>
    `<soundObject type="blue.soundObject.LineObject"><startTime>${start}</startTime><subjectiveDuration>2</subjectiveDuration>${lines}</soundObject>`;
  const place = (body) => replace(canonical, '</soundLayer>', body + '</soundLayer>');
  const shared = place(
    object(0, line('gain') + line('pan') + '<line name="empty" min="0" max="1" version="2"/>') +
      object(1, line('gain', 0.75) + line('pan')),
  );
  add(
    'line voices and tables with reservations',
    replace(shared, '<tables>', '<tables>f1 0 16 10 1'),
  );
  add(
    'line phases in selected region',
    shared
      .replace('<renderStartTime>0', '<renderStartTime>0.5')
      .replace('<renderEndTime>-1', '<renderEndTime>1.5'),
  );
  // The original phrase is silent. The tracker supplies the pitch and the
  // control instrument supplies the gain, so all three paths must work.
  const track = `<soundObject type="blue.soundObject.TrackerObject">
    <subjectiveDuration>2</subjectiveDuration><timeBehavior>2</timeBehavior>
    <stepsPerBeat>1</stepsPerBeat><trackList><steps>2</steps><track>
    <noteTemplate>i1 &lt;START&gt; &lt;DUR&gt; [&lt;pitch&gt; * 2] 0.2</noteTemplate>
    <columns><column><name>pitch</name><type>3</type></column></columns>
    <trackerNotes><trackerNote><field val="220"/></trackerNote>
    <trackerNote><field val="330"/></trackerNote></trackerNotes>
    </track></trackList></soundObject>`;
  add(
    'tracker tones with line gain',
    place(object(0, line('gain')) + track)
      .replace('i1 0 2 440 0.2', 'i1 0 2 440 0')
      .replace('aenv * iamp,', 'aenv * iamp * gkgain,')
      .replace('<globalOrc>', '<globalOrc>gkgain init 0'),
  );
}
