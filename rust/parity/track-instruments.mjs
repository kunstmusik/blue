import { builder, widget } from './project4.mjs';

export function trackInstrumentCases({ add, canonical, replace, rejectSubset }) {
  const voice =
    '<instrument type="blue.orchestra.GenericInstrument">' +
    '<name>Track voice</name><instrumentText>aTrack init p5&#10;outs aTrack, aTrack</instrumentText>' +
    '</instrument>';
  const disabled =
    '<instrumentAssignment arrangementId="8" isEnabled="false">' +
    voice +
    '</instrumentAssignment>';
  const phrase = (text) =>
    '<soundObject type="blue.soundObject.GenericScore"><subjectiveDuration>2</subjectiveDuration><timeBehavior>2</timeBehavior><score>' +
    text +
    '</score></soundObject>';
  const track = (id, body) => '<track name="Sine" uniqueId="' + id + '">' + body + '</track>';
  const group = (body) =>
    '<trackLayerGroup name="Owned sources" uniqueId="track-owners"><tracks>' +
    body +
    '</tracks></trackLayerGroup>';
  const append = (xml, body) => replace(xml, '  </score>', group(body) + '  </score>');
  const project = canonical.replace('</arrangement>', disabled + '</arrangement>');
  const assigned = phrase('i-1.250 0 1 330 0.25');
  const missing = track('missing', phrase('i1 1 1 880 0.2'));
  add(
    'Track-owned instrument with reserved arrangement ID',
    append(project, track('track-voice', voice + assigned) + missing),
    {
      csdIncludes: ['\tinstr 9\t;Track voice', 'i-9.250\t0.0\t1\t330\t0.25'],
    },
  );
  add(
    'Track-owned disabled instrument leaves score p1 unchanged',
    append(
      project,
      track(
        'track-voice',
        voice.replace('<instrument ', '<instrument enabled="false" ') + assigned,
      ) + missing,
    ),
    { csdIncludes: ['i-1.250\t0.0\t1\t330\t0.25'] },
  );

  const control = widget(
    'Knob',
    'track-gain-widget',
    '<objectName>gain</objectName><automationAllowed>true</automationAllowed><value>0.25</value>',
  );
  const builderVoice = builder(
    control,
    'aTrack init &lt;gain&gt;&#10;blueMixerOut(aTrack, aTrack)',
    '<bsbParameterList><parameter name="gain" uniqueId="track-gain" min="0" max="1" value="0.25"/></bsbParameterList>',
  );
  const master = canonical.match(/<channel>[\s\S]*?<\/channel>/)[0];
  const source = master
    .replace('<channel>', '<channel association="track-voice">')
    .replace('<name>Master</name>', '<name>Separate caption</name>')
    .replaceAll('fixture-master', 'owned-source');
  const routed = append(canonical, track('track-voice', builderVoice + assigned) + missing)
    .replace('<enabled>false</enabled>', '<enabled>true</enabled>')
    .replace(
      /<channelList listName="Orchestra" list="channels"\s*\/>/,
      '<channelListGroups><channelList listName="Owned sources" association="track-owners">' +
        source +
        '</channelList></channelListGroups><channelList listName="Orchestra" list="channels"/>',
    );
  add('Track-owned builder enumerates controls and routes by UID', routed, {
    csdIncludes: ['ga_bluemix_0_0 += aTrack'],
  });
  const clip =
    '<audioClip><audioFile>media/held.wav</audioFile><numChannels>2</numChannels>' +
    '<audioDuration>3</audioDuration><start>1</start><duration>2</duration></audioClip>';
  add(
    'Track-owned instrument retains mixed clip order',
    append(
      project,
      track('track-voice', builderVoice + assigned + clip + phrase('i1 2 1 220 0.1')),
    ),
    { compile: null },
  );
  rejectSubset(
    'Track-owned instrument rejects multiple owners in one Track',
    append(project, track('track-voice', voice + builderVoice + assigned)),
  );
}
