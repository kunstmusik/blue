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
  add(
    'named line sentinel and dormant repeat preserve clipped phases',
    place(
      object(
        0,
        '<timeBehavior>NOT_SUPPORTED</timeBehavior><repeatPoint>0.25</repeatPoint>' + line('gain'),
      ),
    )
      .replace('<renderStartTime>0', '<renderStartTime>0.5')
      .replace('<renderEndTime>-1', '<renderEndTime>1.5'),
    { csdIncludes: ['i2\t0.0\t1\t0.25\t0.75\t1'] },
  );
  for (const attribute of ['name', 'varName']) {
    add(
      'named line empty ' + attribute + ' uses the saved control name',
      place(
        object(0, '<timeBehavior>-1</timeBehavior>' + line('').replace('name=', attribute + '=')),
      ),
      { csdIncludes: ['gkline0\ttablei kphase, p6, 1'] },
    );
  }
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

  const zakLine = (channel, value = 1) =>
    line('unused', value)
      .replace('<line name="unused"', `<zakline channel="${channel}"`)
      .replace('</line>', '</zakline>');
  const zak = (start, lines) =>
    `<soundObject type="blue.soundObject.ZakLineObject"><startTime>${start}</startTime><subjectiveDuration>2</subjectiveDuration><zakSpace>64</zakSpace>${lines}</soundObject>`;
  const zakProject = (xml) => replace(xml, '<globalOrc>', '<globalOrc>zakinit 1, 8\n');
  const zakScore = zakProject(
    place(
      zak(0, zakLine(3) + zakLine(0) + '<zakline channel="7" min="0" max="1" version="2"/>') +
        zak(1, zakLine(3, 0.75)),
    ),
  );
  add(
    'zak line voices and table reservations',
    replace(zakScore, '<tables>', '<tables>f1 0 16 10 1'),
    {
      csdIncludes: ['zkw kline, 3', 'zkw kline, 0', 'f2 0 16384 -7 0 4096 1 0 0.5 12288 0'],
    },
  );
  add(
    'zak line phases with both ends clipped',
    zakScore
      .replace('<renderStartTime>0', '<renderStartTime>0.5')
      .replace('<renderEndTime>-1', '<renderEndTime>1.5'),
    {
      csdIncludes: ['i2\t0.0\t1\t0.25\t0.75\t1', 'i2\t0.5\t0.5\t0\t0.25\t2'],
    },
  );
  add(
    'zak sentinel and dormant repeat preserve clipped phases',
    zakScore
      .replaceAll(
        '<zakSpace>',
        '<timeBehavior>NOT_SUPPORTED</timeBehavior><repeatPoint>0.25</repeatPoint><zakSpace>',
      )
      .replace('<renderStartTime>0', '<renderStartTime>0.5')
      .replace('<renderEndTime>-1', '<renderEndTime>1.5'),
    {
      csdIncludes: ['i2\t0.0\t1\t0.25\t0.75\t1', 'i2\t0.5\t0.5\t0\t0.25\t2'],
    },
  );
  add(
    'zak line phases with open end',
    replace(zakScore, '<renderStartTime>0', '<renderStartTime>1.5'),
    {
      csdIncludes: ['i2\t0.0\t0.5\t0.75\t1\t1', 'i2\t0.0\t1.5\t0.25\t1\t2'],
    },
  );
  add(
    'zak line phases under a scaled poly object',
    zakProject(
      place(
        '<soundObject type="blue.soundObject.PolyObject"><startTime>1</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>0</timeBehavior><soundLayer>' +
          zak(0, zakLine(3)) +
          '</soundLayer></soundObject>',
      ),
    ),
    { csdIncludes: ['i2\t1.0\t4\t0\t1\t1'] },
  );
}
