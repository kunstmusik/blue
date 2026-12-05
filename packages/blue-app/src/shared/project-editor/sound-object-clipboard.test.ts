import { expect, it } from 'vite-plus/test';
import { AudioClip, TimeContext } from '@blue/data';
import { clipboardLibraryRefs, readClipboardItem } from './sound-object-clipboard';

it('loads standalone AudioClip XML with independent excerpt values', () => {
  const xml = `<audioClip><audioFile>offline.wav</audioFile><fileStart>6</fileStart>
    <duration>4</duration><subjectiveDuration type="beats">4</subjectiveDuration>
    <audioTiming version="1" mode="sync" endSeconds="8" sourceBpm="120"/>
  </audioClip>`;
  const first = readClipboardItem(xml, clipboardLibraryRefs()) as AudioClip;
  const copy = AudioClip.copyFrom(first);
  copy.editTiming(new TimeContext(), { kind: 'excerpt', startSeconds: 6, endSeconds: 7 });
  expect(first.getExcerpt()?.endSeconds).toBe(8);
  expect(copy.getExcerpt()?.endSeconds).toBe(7);
  expect(() =>
    readClipboardItem(xml.replace('<duration>4', '<duration>5'), clipboardLibraryRefs()),
  ).toThrow(/aliases disagree/);
  expect(() => readClipboardItem('<audioTiming version="1"/>', clipboardLibraryRefs())).toThrow();
});
