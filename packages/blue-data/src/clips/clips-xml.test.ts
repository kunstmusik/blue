import { describe, it, expect } from 'vite-plus/test';
import { readProjectXml } from '../blue-data/xml-policy';
import { BlueData } from '../blue-data';
import { AudioClip } from '../score/audio/audio-clip';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { GenericScore } from '../sound-objects/generic-score';
import { PolyObject } from '../sound-objects/poly-object';
import { TimePosition } from '../time/time-position';
import { TimeDuration } from '../time/time-duration';
import { Instance } from '../sound-objects/instance';
import { authoredClipsFixture, clipFixture } from './clips-test-fixtures';

describe('project Clips version 1', () => {
  it('omits absent or empty sections and retains empty scenes', () => {
    const { data } = clipFixture();
    const original = data.saveToString();
    expect(original).not.toContain('<clips');
    expect(
      BlueData.loadFromString(
        original.replace('</blueData>', '<clips version="1"/></blueData>'),
      ).saveToString(),
    ).toBe(original);
    const scene = data.getClips().addScene();
    expect(BlueData.loadFromString(data.saveToString()).getClips().scenes).toEqual([scene]);
  });
  it('defers references and targets, writes authored row and Score column order', () => {
    const { data } = authoredClipsFixture();
    const xml = data.saveToString();
    expect(xml.indexOf('</score>')).toBeLessThan(xml.indexOf('<clips '));
    const section = xml.match(/<clips version="1">[\s\S]*?<\/clips>/)![0];
    expect(section.indexOf('id="clip-a"')).toBeLessThan(section.indexOf('<stop'));
    const first = xml
      .replace(section, '')
      .replace(/(<blueData[^>]*>)/, '$1' + section.replace('#536e91', '#536E91'));
    const restored = BlueData.loadFromString(first);
    const cell = restored.getClips().getCell('verse', 'g1', 't-g1');
    expect(cell?.kind === 'clip' && (cell.item as Instance).getSoundObject()).toBe(
      restored.getSoundObjectLibrary().getAllObjects()[0],
    );
    expect(restored.saveToString()).toBe(xml);
  });
  it('rejects Clips that refer to duplicate root group IDs with distinct Track IDs', () => {
    const { data, audio } = clipFixture();
    const legacyXml = data.saveToString().replace('uniqueId="g2"', 'uniqueId="g1"');
    expect(BlueData.loadFromString(legacyXml).saveToString()).toBe(legacyXml);

    const payload = audio.saveAsXML().toXml();
    const scene = `<clips version="1"><scene id="verse" name="Verse" color="#000000">
      <clip id="drums" groupId="g1" trackId="t-g1" mode="loop">${payload}</clip>
      <clip id="bass" groupId="g1" trackId="t-g2" mode="oneShot">${payload}</clip>
    </scene></clips>`;
    const result = readProjectXml(legacyXml.replace('</blueData>', scene + '</blueData>'));
    expect(result.ok).toBe(false);
    expect(result.diagnostics.at(-1)).toMatchObject({
      severity: 'error',
      path: '/blueData/clips[1]/scene[1]/clip[1]/@groupId',
      member: '@groupId',
      value: 'g1',
      message: expect.stringContaining('g1'),
    });
  });
  it('guards authored cells and serialization against an ambiguous root group ID', () => {
    const { data, other, audio } = clipFixture();
    other.setUniqueId('g1');
    const clips = data.getClips();
    const scene = clips.addScene();
    const cell = {
      kind: 'clip',
      groupId: 'g1',
      trackId: 't-g1',
      id: 'drums',
      mode: 'oneShot',
      item: audio,
    } as const;
    expect(() => clips.setCell(scene.id, cell)).toThrow(/ambiguous.*g1/i);
    expect(scene.cells).toHaveLength(0);
    scene.cells.push(cell);
    expect(() => data.saveToString()).toThrow(/ambiguous.*g1/i);
  });
  it('preserves distinct IDs and whitespace in scene names through two round trips', () => {
    const { data, audio } = clipFixture();
    const payload = audio.saveAsXML().toXml();
    const section = `<clips version="1">
      <scene id="scene&#9;one" name="First&#9;bar&#10;and&#13;second" color="#000000">
        <clip id="clip&#9;one" groupId="g1" trackId="t-g1" mode="loop">${payload}</clip>
      </scene>
      <scene id="scene one" name="Third&#13;&#10;bar&#9;and fourth" color="#000000">
        <clip id="clip one" groupId="g2" trackId="t-g2" mode="oneShot">${payload}</clip>
      </scene>
    </clips>`;
    const expected = [
      {
        id: 'scene\tone',
        name: 'First\tbar\nand\rsecond',
        cells: [{ kind: 'clip', id: 'clip\tone', groupId: 'g1', trackId: 't-g1' }],
      },
      {
        id: 'scene one',
        name: 'Third\r\nbar\tand fourth',
        cells: [{ kind: 'clip', id: 'clip one', groupId: 'g2', trackId: 't-g2' }],
      },
    ];
    let xml = data.saveToString().replace('</blueData>', section + '</blueData>');
    for (let iteration = 0; iteration <= 2; iteration++) {
      const reopened = BlueData.loadFromString(xml);
      expect(reopened.getClips().scenes).toMatchObject(expected);
      xml = reopened.saveToString();
    }
  });
  it.each([
    ['future', '<clips version="2"/>'],
    ['missing version', '<clips/>'],
    ['duplicate section', '<clips version="1"/><clips version="1"/>'],
    ['meaningful text', '<clips version="1">bad</clips>'],
    ['unknown child', '<clips version="1"><row/></clips>'],
    ['blank ID', '<scene id=" " name="A" color="#000000"/>'],
    ['blank name', '<scene id="r" name=" " color="#000000"/>'],
    ['bad color', '<scene id="r" name="A" color="#123"/>'],
    ['unknown attribute', '<scene id="r" name="A" color="#000000" foo="x"/>'],
    [
      'repeated row',
      '<scene id="r" name="A" color="#000000"/><scene id="r" name="B" color="#000000"/>',
    ],
    ['nonexistent Track', '<stop groupId="g1" trackId="t-g2"/>'],
    ['duplicate cell', '<stop groupId="g1" trackId="t-g1"/><stop groupId="g1" trackId="t-g1"/>'],
    ['absent payload', '<clip groupId="g1" trackId="t-g1" mode="loop" id="a"/>'],
    ['bad mode', '<clip groupId="g1" trackId="t-g1" mode="free" id="a"><audioClip/></clip>'],
  ])('rejects %s with project provenance', (_case, body) => {
    const { data } = clipFixture();
    const section = body.startsWith('<clips')
      ? body
      : '<clips version="1">' +
        (body.startsWith('<scene')
          ? body
          : '<scene id="r" name="A" color="#101010">' + body + '</scene>') +
        '</clips>';
    const original = data.saveToString();
    const result = readProjectXml(original.replace('</blueData>', section + '</blueData>'));
    expect(result.ok).toBe(false);
    expect(result.diagnostics.at(-1)?.path).toContain('clips');
    expect(data.saveToString()).toBe(original);
  });
  function projectWithPayload(payload: string, more = '') {
    const { data } = clipFixture();
    const row = (id: string, body: string) =>
      '<scene id="' + id + '" name="Row" color="#abcdef">' + body + '</scene>';
    const clip = (body: string) =>
      '<clip id="c" groupId="g1" trackId="t-g1" mode="loop">' + body + '</clip>';
    return data
      .saveToString()
      .replace(
        '</blueData>',
        '<clips version="1">' +
          row('one', clip(payload)) +
          (more ? row('two', clip(more)) : '') +
          '</clips></blueData>',
      );
  }

  it('uses existing historical AudioClip aliases and current typed payloads', () => {
    const legacy =
      '<audioClip><audioFile>samples/sound.wav</audioFile><start>0</start><duration>3</duration></audioClip>';
    const data = BlueData.loadFromString(projectWithPayload(legacy));
    const cell = data.getClips().getCell('one', 'g1', 't-g1');
    expect(
      cell?.kind === 'clip' && cell.item instanceof AudioClip && cell.item.getAudioFile(),
    ).toBe('samples/sound.wav');
    const xml = data.saveToString();
    expect(
      cell?.kind === 'clip' &&
        cell.item.getSubjectiveDuration().toBeats(data.getScore().getTimeContext()),
    ).toBe(3);
    expect(xml).toContain('<subjectiveDuration type="BEATS">');
    expect(BlueData.loadFromString(xml).saveToString()).toBe(xml);
    const sound =
      '<soundObject type="blue.soundObject.GenericScore"><startTime>0</startTime><subjectiveDuration>3</subjectiveDuration><score>  i1 0 1\n  ; hello  </score></soundObject>';
    const normal = BlueData.loadFromString(projectWithPayload(sound)).saveToString();
    expect(normal).toContain('  i1 0 1\n  ; hello  ');
    expect(BlueData.loadFromString(normal).saveToString()).toBe(normal);
  });

  it('reopens legacy unsigned AudioClip colors from Score and Clips together', () => {
    const { data, audio, group } = clipFixture();
    audio.setBackgroundColor(-1096636);
    group[0]!.push(audio);
    const scene = data.getClips().addScene();
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'color-clip',
      groupId: 'g1',
      trackId: 't-g1',
      mode: 'oneShot',
      item: AudioClip.copyFrom(audio),
    });
    const canonical = data.saveToString();
    const unsigned = canonical.replaceAll(
      '<backgroundColor>-1096636</backgroundColor>',
      '<backgroundColor>4293870660</backgroundColor>',
    );
    expect(unsigned.match(/<backgroundColor>4293870660<\/backgroundColor>/g)).toHaveLength(2);
    const reopened = BlueData.loadFromString(unsigned);
    const tracks = reopened
      .getScore()
      .find((group) => group instanceof TrackLayerGroup && group.getUniqueId() === 'g1') as
      | TrackLayerGroup
      | undefined;
    const scoreItem = tracks?.[0]?.[0];
    expect(scoreItem).toBeInstanceOf(AudioClip);
    const cell = reopened.getClips().getCell(scene.id, 'g1', 't-g1');
    expect(scoreItem?.getBackgroundColor()).toBe(-1096636);
    expect(cell).toMatchObject({ kind: 'clip', id: 'color-clip', mode: 'oneShot' });
    expect(cell?.kind === 'clip' && cell.item.getBackgroundColor()).toBe(-1096636);
    expect(reopened.saveToString()).toBe(canonical);
  });

  it('preserves referenced carriage returns in clip audio paths and display names', () => {
    let xml = projectWithPayload(
      '<audioClip><name>Room&#13;Take</name><audioFile>samples/Room&#13;Take.wav</audioFile>' +
        '<start>0</start><duration>3</duration></audioClip>',
    );
    for (let iteration = 0; iteration <= 2; iteration++) {
      const reopened = BlueData.loadFromString(xml);
      const cell = reopened.getClips().getCell('one', 'g1', 't-g1');
      expect(cell?.kind === 'clip' && cell.item.getName()).toBe('Room\rTake');
      expect(
        cell?.kind === 'clip' && cell.item instanceof AudioClip && cell.item.getAudioFile(),
      ).toBe('samples/Room\rTake.wav');
      xml = reopened.saveToString();
    }
  });

  it('preserves referenced carriage returns and ordinary line feeds in clip SoundObject text', () => {
    let xml = projectWithPayload(
      '<soundObject type="blue.soundObject.GenericScore"><startTime>0</startTime>' +
        '<subjectiveDuration>3</subjectiveDuration><score>  i1 0 1&#13;\n  ; hello  </score></soundObject>',
    );
    for (let iteration = 0; iteration <= 2; iteration++) {
      const reopened = BlueData.loadFromString(xml);
      const cell = reopened.getClips().getCell('one', 'g1', 't-g1');
      expect(
        cell?.kind === 'clip' && cell.item instanceof GenericScore && cell.item.getScoreText(),
      ).toBe('  i1 0 1\r\n  ; hello  ');
      xml = reopened.saveToString();
    }
  });

  it('rejects ambiguous content, invalid local timing, incompatible types, and duplicate identities', () => {
    const { audio } = clipFixture();
    const valid = audio.saveAsXML().toXml();
    audio.setStartTime(TimePosition.beats(1));
    const moved = audio.saveAsXML().toXml();
    audio.setStartTime(TimePosition.beats(0));
    audio.setSubjectiveDuration(TimeDuration.beats(0));
    const payloads = [
      projectWithPayload(valid, valid),
      projectWithPayload(valid + valid),
      projectWithPayload(new PolyObject().saveAsXML().toXml()),
      projectWithPayload(moved),
      projectWithPayload(audio.saveAsXML().toXml()),
      projectWithPayload(valid.replace('samples/pulse.wav', '   ')),
      projectWithPayload('<soundObject type="example.Unknown"/>'),
      projectWithPayload(
        '<soundObject type="blue.soundObject.Instance"><soundObjectReference soundObjectLibraryID="not-here"/></soundObject>',
      ),
    ];
    for (const xml of payloads) {
      const result = readProjectXml(xml, { kind: 'project', label: 'Clips fixture' });
      expect(result.ok).toBe(false);
      expect(result.diagnostics.at(-1)).toMatchObject({
        source: { kind: 'project', label: 'Clips fixture' },
        path: expect.stringContaining('/clips'),
        recovery: expect.any(String),
      });
    }
  });
});

it('validates and retains a bounded offline AudioClip through the owning project root', () => {
  const { data } = clipFixture();
  const original = data.saveToString();
  const timing = '<audioTiming version="1" mode="sync" endSeconds="8" sourceBpm="120"/>';
  const section = `<clips version="1"><scene id="scene" name="Audio" color="#000000">
    <clip groupId="g1" trackId="t-g1" id="audio" mode="loop"><audioClip>
      <audioFile>offline.wav</audioFile><fileStart>6</fileStart><start>0</start><duration>4</duration>
      ${timing}
    </audioClip></clip></scene></clips>`;
  const project = (input: string) => original.replace('</blueData>', input + '</blueData>');
  const loaded = BlueData.loadFromString(project(section));
  const cell = loaded.getClips().getCell('scene', 'g1', 't-g1');
  expect(cell?.kind).toBe('clip');
  const item = (cell as { item: AudioClip }).item;
  expect(item.getExcerpt()).toEqual({ mode: 'sync', endSeconds: 8, sourceBpm: 120 });
  const saved = loaded.saveToString();
  expect(BlueData.loadFromString(saved).saveToString()).toBe(saved);

  const repitchProcessing = project(
    section.replace(
      timing,
      '<audioTiming version="1" mode="repitch" endSeconds="8" sourceBpm="120"/>' +
        '<audioProcessing version="1" gainDb="-3" transpose="2" detune="15" reverse="true" invertPolarity="true" channelMode="mono"/>',
    ),
  );
  const loadedRepitch = BlueData.loadFromString(repitchProcessing);
  const repitchCell = loadedRepitch.getClips().getCell('scene', 'g1', 't-g1');
  expect(repitchCell?.kind).toBe('clip');
  const repitchItem = (repitchCell as { item: AudioClip }).item;
  expect(repitchItem.getExcerpt()).toEqual({ mode: 'repitch', endSeconds: 8, sourceBpm: 120 });
  expect(repitchItem.getGainDb()).toBe(-3);
  expect(repitchItem.getTransposeSemitones()).toBe(2);
  expect(repitchItem.getDetuneCents()).toBe(15);
  expect(repitchItem.isReverse()).toBe(true);
  expect(repitchItem.isInvertPolarity()).toBe(true);
  expect(repitchItem.getChannelMode()).toBe('mono');
  expect(BlueData.loadFromString(loadedRepitch.saveToString()).saveToString()).toBe(
    loadedRepitch.saveToString(),
  );
  for (const bad of [
    timing + timing,
    timing.replace('version="1"', 'version="2"'),
    timing.replace('mode="sync"', 'mode="original"'),
    timing.replace('sourceBpm="120"', 'unknown="120"'),
    timing.replace('endSeconds="8"', 'endSeconds="6"'),
    timing.replace('endSeconds="8"', 'endSeconds="8junk"'),
    timing.replace('/>', '>payload</audioTiming>'),
  ]) {
    const rejected = readProjectXml(project(section.replace(timing, bad)));
    expect(rejected.ok).toBe(false);
    expect(rejected.diagnostics.at(-1)?.path).toContain('audioClip');
  }
});
