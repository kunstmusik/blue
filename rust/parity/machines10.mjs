import { builder, classic, widget } from './project4.mjs';

export function machineCases({ add, canonical, replace }) {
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
