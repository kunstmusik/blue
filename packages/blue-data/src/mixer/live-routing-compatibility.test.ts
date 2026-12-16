import { describe, expect, it } from 'vite-plus/test';
import { makeLiveRoutingFixture } from '../blue-data/live-routing-test-fixtures';
import { readProjectXml } from '../blue-data/xml-policy';
import { readResourceXml } from '../resource-xml-policy';
import { Element } from '../serialization/xml-reader';
import { Effect } from './effect';
import { buildLiveRoutingPlan, projectLiveRoutingMixer } from './live-routing-plan';
import { Mixer } from './mixer';

describe('saved mixer compatibility with live routing', () => {
  it('preserves Java Master aliases and historical Send defaults without loading a live plan', () => {
    const saved = Element.parse(
      '<mixer><channelList list="channels"><channel><name>1</name><outChannel>master</outChannel>' +
        '<effectsChain bin="pre"><send><sendChannel>master</sendChannel></send></effectsChain>' +
        '</channel></channelList></mixer>',
    );
    const mixer = Mixer.loadFromXML(saved);
    const strip = mixer.getChannels()[0]!;
    expect(strip.getOutChannel()).toBe('Master');
    const [send] = strip.getSends();
    expect(send?.getSendChannel()).toBe('Master');
    expect(send?.getLevel()).toBe(1);
    expect(send?.isEnabled()).toBe(true);
    expect(buildLiveRoutingPlan(projectLiveRoutingMixer(mixer)).strips[0]?.outputId).toBe(
      mixer.getMaster().getRuntimeIdentity(),
    );
    expect(mixer.saveAsXML().toXml()).not.toContain('route-strip');
  });

  it('keeps route XML and ordinary Disk output stable across a fresh load', () => {
    const { data } = makeLiveRoutingFixture('two-returns');
    const xml = data.saveToString();
    const project = readProjectXml(xml);
    expect(project.ok).toBe(true);
    if (!project.ok) return;
    expect(project.value.getMixer().saveAsXML().toXml()).toBe(data.getMixer().saveAsXML().toXml());
    const old = data.toDiskCSD();
    const reopened = project.value.toDiskCSD();
    expect(reopened).toBe(old);
    expect(reopened).not.toContain('blueMixerRoute');
  });

  it('keeps effect resources independent across Library and BlueShare loads', () => {
    const { data, roomEffect } = makeLiveRoutingFixture('two-returns');
    const xml = roomEffect.saveAsXML().toXml();
    const library = readResourceXml('effect', xml, {
      kind: 'library',
      label: 'Library return effect',
    });
    const share = readResourceXml('effect', xml, {
      kind: 'effect',
      label: 'BlueShare return effect',
    });
    expect(library.ok).toBe(true);
    expect(share.ok).toBe(true);
    if (!library.ok || !share.ok) return;
    expect(library.value).toBeInstanceOf(Effect);
    expect(share.value).toBeInstanceOf(Effect);
    const loaded = library.value as Effect;
    expect(loaded.getRuntimeIdentity()).not.toBe((share.value as Effect).getRuntimeIdentity());
    loaded.setCode('aout1 = ain1\naout2 = ain2');
    expect((share.value as Effect).saveAsXML().toXml()).toBe(xml);
    expect(data.getMixer().getSubChannels()[0]?.getPreEffects()[0]).toBe(roomEffect);
  });

  it('keeps unsupported routing out of the active plan and leaves failed loads atomic', () => {
    const { data, lead } = makeLiveRoutingFixture();
    const valid = data.saveToString();
    const malformed = valid.replace(
      '<outChannel>Master</outChannel>',
      '<outChannel><invalid/></outChannel>',
    );
    expect(readProjectXml(malformed).ok).toBe(false);
    expect(data.saveToString()).toBe(valid);
    lead.setOutChannel('Missing');
    expect(() => buildLiveRoutingPlan(projectLiveRoutingMixer(data.getMixer()))).toThrow(/Missing/);
    expect(lead.getOutChannel()).toBe('Missing');
    data.getMixer().setEnabled(false);
    expect(
      data.toRealtimePlaybackCSD(undefined, false, undefined, { routing: true }).liveMixer,
    ).toBeUndefined();
    expect(data.toDiskCSD()).not.toContain('instr BlueMixer');
  });
});
