import { describe, expect, it } from 'vite-plus/test';
import { Element } from '../serialization/xml-reader';
import { Track } from './track/track';
import { TrackLayerGroup } from './track/track-layer-group';
import { PatternLayer } from './patterns/pattern-layer';
import { PatternsLayerGroup } from './patterns/patterns-layer-group';
import { PatternData } from './patterns/pattern-data';
import { TimeContext } from '../time/time-context';
import { TimeBase } from '../time/time-base';
import { AudioClip } from './audio/audio-clip';
import { SoundLayer } from '../sound-objects/sound-layer';
import '../sound-objects/sound-object-registry';

describe('timeline owner acceptance', () => {
  it.each([
    [Track.loadFromXML, '<track future="x"/>'],
    [Track.loadFromXML, '<track muted="yes"/>'],
    [Track.loadFromXML, '<track heightIndex="0junk"/>'],
    [Track.loadFromXML, '<track customHeight="57px"/>'],
    [Track.loadFromXML, '<track><backgroundColor>1junk</backgroundColor></track>'],
    [
      Track.loadFromXML,
      '<track><instrument type="blue.orchestra.GenericInstrument"/><instrument type="blue.orchestra.GenericInstrument"/></track>',
    ],
    [Track.loadFromXML, '<track><soundObject type="blue.soundObject.PolyObject"/></track>'],
    [TrackLayerGroup.loadFromXML, '<trackLayerGroup><tracks><foreign/></tracks></trackLayerGroup>'],
    [
      TrackLayerGroup.loadFromXML,
      '<trackLayerGroup><defaultHeightIndex>0junk</defaultHeightIndex></trackLayerGroup>',
    ],
    [PatternLayer.loadFromXML, '<patternLayer solo="yes"/>'],
    [
      PatternLayer.loadFromXML,
      '<patternLayer><backgroundColor>NaN</backgroundColor></patternLayer>',
    ],
    [PatternLayer.loadFromXML, '<patternLayer><soundObject type="foreign"/></patternLayer>'],
    [
      PatternsLayerGroup.loadFromXML,
      '<patternsLayerGroup><patternBeatsLength>0</patternBeatsLength></patternsLayerGroup>',
    ],
    [
      PatternsLayerGroup.loadFromXML,
      '<patternsLayerGroup><patternLayers><foreign/></patternLayers></patternsLayerGroup>',
    ],
    [PatternData.loadFromXML, '<patternData>102</patternData>'],
    [PatternData.loadFromXML, '<patternData><foreign/></patternData>'],
    [AudioClip.loadFromXML, '<audioClip><fadeIn>-1</fadeIn></audioClip>'],
    [AudioClip.loadFromXML, '<audioClip><fadeInType>UNKNOWN</fadeInType></audioClip>'],
    [AudioClip.loadFromXML, '<audioClip><numChannels>2junk</numChannels></audioClip>'],
    [AudioClip.loadFromXML, '<audioClip><start>1</start><startTime>2</startTime></audioClip>'],
    [AudioClip.loadFromXML, '<audioClip future="x"/>'],
    [AudioClip.loadFromXML, '<audioClip><audioProcessing version="2"/></audioClip>'],
    [AudioClip.loadFromXML, '<audioClip><audioProcessing version="1" extra="1"/></audioClip>'],
    [AudioClip.loadFromXML, '<audioClip><audioProcessing version="1" gainDb="30"/></audioClip>'],
    [
      AudioClip.loadFromXML,
      '<audioClip><audioProcessing version="1" transpose="1.5"/></audioClip>',
    ],
    [
      AudioClip.loadFromXML,
      '<audioClip><audioProcessing version="1" channelMode="quad"/></audioClip>',
    ],
    [AudioClip.loadFromXML, '<audioClip><audioProcessing version="1" reverse="yes"/></audioClip>'],
    [
      AudioClip.loadFromXML,
      '<audioClip><audioProcessing version="1"><child/></audioProcessing></audioClip>',
    ],
    [SoundLayer.loadFromXML, '<soundLayer><future/></soundLayer>'],
  ])('rejects malformed timeline XML %#', (load, xml) => {
    expect(() => load(Element.parse(xml))).toThrow();
  });

  // Java AudioClip revisions 28c14ae6, 6861d7e5 and 3ca3f405 establish these standalone forms.
  it('canonicalizes historical AudioClip timing and retains whole-file repetition', () => {
    const clip = AudioClip.loadFromXML(
      Element.parse(
        '<audioClip><audioDuration>10</audioDuration><fileStart>1.25</fileStart><start>3</start><duration>4</duration></audioClip>',
      ),
    );
    const context = new TimeContext();
    expect(clip.getStartTime().toBeats(context)).toBe(3);
    expect(clip.getSubjectiveDuration().getTimeBase()).toBe(TimeBase.BEATS);
    expect(clip.getSubjectiveDuration().toBeats(context)).toBe(4);
    expect(clip.getFileStartTime()).toBe(1.25);
    expect(clip.isLooping()).toBe(true);
    const saved = clip.saveAsXML();
    expect(saved.getElement('startTime')?.getAttribute('type')).toBe('BEATS');
    expect(saved.getElement('subjectiveDuration')?.getTextString('csoundBeats')).toBe('4');
    expect(saved.hasElement('audioTiming')).toBe(false);
    expect(saved.hasElement('audioProcessing')).toBe(false);
    expect(AudioClip.loadFromXML(saved).saveAsXML().toXml()).toBe(saved.toXml());
  });

  it.each([
    ['-2147483648', -2147483648],
    ['2147483647', 2147483647],
    ['2147483648', -2147483648],
    ['4294967295', -1],
    ['4293870660', -1096636],
    ['-1096636', -1096636],
    ['4210752', 4210752],
  ])('preserves standalone AudioClip color bits for %s', (value, canonical) => {
    const clip = AudioClip.loadFromXML(
      Element.parse(`<audioClip><backgroundColor>${value}</backgroundColor></audioClip>`),
    );
    expect(clip.getBackgroundColor()).toBe(canonical);
    const saved = clip.saveAsXML();
    expect(saved.getTextString('backgroundColor')).toBe(String(canonical));
    expect(AudioClip.loadFromXML(saved).getBackgroundColor()).toBe(canonical);
  });

  it.each(['', '0xFFEF4444', '-1096636junk', '1.5', '1e2', '-2147483649', '4294967296'])(
    'diagnoses invalid standalone AudioClip color %j',
    (value) => {
      expect(() =>
        AudioClip.loadFromXML(
          Element.parse(`<audioClip><backgroundColor>${value}</backgroundColor></audioClip>`),
        ),
      ).toThrow(/audioClip.*backgroundColor/);
    },
  );

  it('normalizes AudioClip edits before writing and keeps copies independent', () => {
    const original = new AudioClip();
    original.setBackgroundColor(4293870660);
    expect(original.getBackgroundColor()).toBe(-1096636);
    expect(original.saveAsXML().getTextString('backgroundColor')).toBe('-1096636');

    const copy = AudioClip.copyFrom(original);
    copy.setBackgroundColor(0x80ff00ff);
    expect(copy.getBackgroundColor()).toBe(-2130771713);
    expect(original.getBackgroundColor()).toBe(-1096636);

    for (const invalid of [NaN, Infinity, 1.5, -2147483649, 4294967296]) {
      expect(() => copy.setBackgroundColor(invalid)).toThrow(RangeError);
    }
    expect(copy.getBackgroundColor()).toBe(-2130771713);
  });

  it('serializes a compact pattern without changing canonical vector size', () => {
    const data = new PatternData();
    data.setPattern(32, true);
    data.setPattern(32, false);
    const before = data.getPatterns();
    expect(data.saveAsXML().getTextString()).toHaveLength(16);
    expect(data.getPatterns()).toEqual(before);
  });
});
