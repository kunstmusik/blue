import { Effect, Element, XmlLoadError } from '@blue/data';
import { expect, it } from 'vite-plus/test';
import { applyEffectEditablePatchToEffect } from './patch-mixer-bluelive';
import { loadEffectSnapshot } from './snapshot-xml';
import { clipboardLibraryRefs, readClipboardItem } from './sound-object-clipboard';

const graphic = `<graphicInterface>
  <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLineObject" uniqueId="curve">
    <objectName>curve</objectName><lines><line version="2" name="env" min="0" max="1">
      <linePoint x="0.75" y="1"/><linePoint x="0.5" y="0"/>
    </line></lines>
  </bsbObject>
</graphicInterface>`;
const effectXml = `<effect><name>Fall</name>${graphic}</effect>`;
const descending = /<linePoint x="0\.75" y="1"\/>\s*<linePoint x="0\.5" y="0"\/>/;

it('replays a retained envelope through a full effect edit without relaxing raw imports', () => {
  expect(() => Effect.loadFromXML(Element.parse(effectXml))).toThrow(/report handler/);
  const canonical = loadEffectSnapshot(effectXml).saveAsXML().toXml();
  const effect = new Effect();
  expect(applyEffectEditablePatchToEffect(effect, { effectXml: canonical })).toBe(true);
  expect(effect.saveAsXML().toXml()).toMatch(descending);
});

it('keeps the envelope on a Sound clipboard round trip', () => {
  const xml = `<soundObject type="blue.soundObject.Sound">
    <instrument type="blue.orchestra.BlueSynthBuilder">${graphic}</instrument>
  </soundObject>`;
  const copy = readClipboardItem(xml, clipboardLibraryRefs());
  const restored = readClipboardItem(copy.saveAsXML().toXml(), clipboardLibraryRefs());
  expect(restored.saveAsXML().toXml()).toMatch(descending);
});

it.each([
  effectXml.replace(
    '<graphicInterface>',
    '<graphicInterface><uniqueNameManager defaultPrefix="bsbObj" nameIndex="1"/>',
  ),
  effectXml.replace('x="0.5"', 'x="bad"'),
])('rejects unrelated warnings and invalid points before changing the effect', (xml) => {
  const effect = new Effect();
  const before = effect.saveAsXML().toXml();
  expect(() => applyEffectEditablePatchToEffect(effect, { effectXml: xml })).toThrow(XmlLoadError);
  expect(effect.saveAsXML().toXml()).toBe(before);
});
