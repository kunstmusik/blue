import { GenericInstrument } from '../instruments/generic-instrument';
import { fitsRoutingScratch } from './csd-live-routing';
import { describe, expect, it } from 'vite-plus/test';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import { BSBDropdown } from '../instruments/blue-synth-builder/bsb-dropdown';
import { prepareSharedScore } from '../score/runtime-score';
import { makeLiveRoutingFixture } from './live-routing-test-fixtures';

describe('scheduled Csound mixer routing', () => {
  it('is optional and leaves the ordinary Disk generator unchanged', () => {
    const { data } = makeLiveRoutingFixture();
    const before = data.toDiskCSD();
    const result = prepareSharedScore(data, { liveMixer: { coldBank: true, routing: true } });
    if (!result.eligible) throw new Error(result.reason);
    const { startup } = result;
    expect(startup.liveMixer?.routing?.strips.some(({ role }) => role === 'source')).toBe(true);
    expect(startup.liveMixer?.routing?.strips.filter(({ role }) => role === 'return')).toEqual([]);
    expect(startup.csdText).toContain(';@blue-live-mixer-routing-v1 2');
    expect(startup.csdText).toContain('blueMixerRouteBegin');
    expect(startup.csdText).toContain('blueMixerRouteChainEntry kMixRouteSite');
    expect(data.toDiskCSD()).toBe(before);
    expect(before).not.toContain('blueMixerRoute');
  });

  it('publishes startup Send destinations and captures a named writer from expanded code', () => {
    const { data, room } = makeLiveRoutingFixture('named-writer');
    const result = prepareSharedScore(data, { liveMixer: { coldBank: true, routing: true } });
    if (!result.eligible) throw new Error(result.reason);
    const { startup } = result;
    const route = startup.liveMixer?.routing;
    const target = route?.strips.find(({ id }) => id === room.getRuntimeIdentity());
    expect(target).toMatchObject({ role: 'return', name: 'Room' });
    expect(route?.namedIngress).toContain(room.getRuntimeIdentity());
    expect(route?.sends.map(({ destination }) => destination)).toEqual([
      target?.slot,
      target?.slot,
    ]);
    expect(startup.csdText).toMatch(/blueMixerRouteSeed \d+, 0, ga_bluesub_Room_0/);
  });
  it('keeps BSB generated routing names and raw installed global bus references', () => {
    const { data, room, hall } = makeLiveRoutingFixture('two-returns');
    const voice = new BlueSynthBuilder();
    const target = new BSBDropdown();
    target.automationAllowed = false;
    target.objectName = 'destination';
    target.dropdownItems = [{ name: 'Room', value: room.getName(), uniqueId: 'room' }];
    voice.getGraphicInterface().getRootGroup().addChild(target);
    voice.setInstrumentText('aTone oscili 0.125, 261\nblueMixerOut "<destination>", aTone, aTone');
    voice.setGlobalOrc('ga_bluesub_Hall_0 init 0');
    data.getArrangement().replaceInstrument('1', voice);
    const result = prepareSharedScore(data, { liveMixer: { routing: true, coldBank: true } });
    if (!result.eligible) throw new Error(result.reason);
    expect(result.startup.csdText).toMatch(/ga_bluesub_Room_0\s*\+=\s*aTone/);
    expect(result.startup.liveMixer?.routing?.namedIngress).toEqual(
      expect.arrayContaining([room.getRuntimeIdentity(), hall.getRuntimeIdentity()]),
    );
  });
  it('renders compatibility-chain Sends through the same graph as saved Post Sends', () => {
    const { data, lead, room, addSend } = makeLiveRoutingFixture('two-returns');
    const extra = addSend(lead, room.getName(), 0.4);
    lead.getPostEffects().splice(lead.getPostEffects().indexOf(extra), 1);
    lead.getEffectsChain().push(extra);

    const result = prepareSharedScore(data, { liveMixer: { routing: true } });
    if (!result.eligible) throw new Error(result.reason);
    const routes = result.startup.liveMixer?.routing;
    const slot = routes?.strips.find(({ id }) => id === room.getRuntimeIdentity())?.slot;
    expect(slot).toBeDefined();
    expect(routes?.sends.find(({ id }) => id === extra.getRuntimeIdentity())).toMatchObject({
      destination: slot,
      amount: 0.4,
    });
    expect(result.startup.csdText).not.toMatch(/;@blue-live-mixer-route-send .*undefined/);
    expect(lead.getEffectsChain()).toContain(extra);
  });

  it('uses valid bus aliases and a finite silence literal without changing authored values', () => {
    const { data, room, lead } = makeLiveRoutingFixture('named-writer');
    room.setName('FX-1');
    for (const strip of data.getMixer().getAllSourceChannels()) {
      for (const send of strip.getSends()) send.setSendChannel('FX-1');
    }
    const voice = data.getArrangement().getInstrumentById('1') as GenericInstrument;
    voice.setText('aTone oscili 0.1, 440\nblueMixerOut "FX-1", aTone, aTone');
    lead.setLevel(-Infinity);
    const result = prepareSharedScore(data, { liveMixer: { routing: true } });
    if (!result.eligible) throw new Error(result.reason);
    expect(result.startup.csdText).not.toContain('ga_bluesub_FX-1');
    expect(result.startup.csdText).toMatch(/ga_bluesub_\w+_0\s*\+=\s*aTone/);
    expect(result.startup.csdText).toContain('init -10000');
    expect(result.startup.csdText).not.toContain('-∞');
    expect(result.startup.liveMixer?.routing?.namedIngress).toContain(room.getRuntimeIdentity());
    expect(lead.getLevel()).toBe(-Infinity);
  });

  it('preserves disabled startup Send ownership and order when opting into routing', () => {
    const { data, hall, room, addSend } = makeLiveRoutingFixture('two-returns');
    hall.setOutChannel('Master');
    const hidden = addSend(hall, room.getName(), 0.25);
    hidden.setEnabled(false);
    const result = prepareSharedScore(data, { liveMixer: { routing: true, coldBank: true } });
    if (!result.eligible) throw new Error(result.reason);
    const routing = result.startup.liveMixer?.routing;
    const send = routing?.sends.find(({ id }) => id === hidden.getRuntimeIdentity());
    expect(send).toMatchObject({ enabled: false, amount: 0.25, gate: 0 });
    expect(result.startup.csdText).toMatch(
      new RegExp(`^;@blue-live-mixer-site.* ${send?.token}$`, 'm'),
    );
    expect(result.startup.csdText).toContain(
      `;@blue-live-mixer-route-send ${send?.token} ${send?.destination} 1 0 0.25 0`,
    );
  });
});

it('uses the fixed mixer for an otherwise valid layout beyond route v1 scratch capacity', () => {
  expect(fitsRoutingScratch(4, 128, 32768)).toBe(true);
  expect(fitsRoutingScratch(4, 128, 32769)).toBe(false);
  const { data } = makeLiveRoutingFixture();
  data.getProjectProperties().ksmps = '8388608';
  const result = prepareSharedScore(data, { liveMixer: { coldBank: true, routing: true } });
  if (!result.eligible) throw Error(result.reason);
  expect(result.startup.liveMixer).toBeDefined();
  expect(result.startup.liveMixer?.routing).toBeUndefined();
  expect(result.startup.csdText).not.toContain('blueMixerRoute');
});

it('installs changed compiled control values before the routed audio block uses them', () => {
  const { data, lead } = makeLiveRoutingFixture('two-returns');
  data.getMixer().setPanningEnabled(true);
  const result = prepareSharedScore(data, { liveMixer: { routing: true } });
  if (!result.eligible) throw Error(result.reason);
  const { csdText } = result.startup;
  const routing = result.startup.liveMixer!.routing!;
  const send = routing.sends[0]!;
  expect(csdText).toContain(`blueMixerRouteSend ${send.token}`);
  expect(csdText).toContain(`${send.amountChannel} = kMixCommittedSendAmount`);
  const sourceSlot = routing.strips.find(({ id }) => id === lead.getRuntimeIdentity())!.slot;
  expect(csdText).toMatch(
    new RegExp(
      `kMixCommittedRole, kMixCommittedLevel, kMixCommittedPan, kMixCommittedGate blueMixerRouteControls ${sourceSlot}\\b`,
    ),
  );
  expect(csdText).toMatch(/gk_blue_auto\d+ = kMixCommittedLevel\b/);
  expect(csdText).toMatch(/gk_blue_auto\d+ = kMixCommittedPan\b/);
});

it('retains an unclassified written bus symbol without inventing a startup return', () => {
  const { data } = makeLiveRoutingFixture('named-writer');
  const lead = data.getArrangement().getInstrumentById('1') as GenericInstrument;
  data.getGlobalOrcSco().setGlobalOrc('ga_bluesub_Unclassified_1 init 0');
  lead.setText(lead.getText() + '\nga_bluesub_Unclassified_1 += aSrc1');
  const result = prepareSharedScore(data, { liveMixer: { routing: true } });
  if (!result.eligible) throw Error(result.reason);
  expect(result.startup.liveMixer?.routing?.unmappedIngress).toEqual(['ga_bluesub_Unclassified_0']);
  expect(
    result.startup.liveMixer?.routing?.strips.some(({ name }) => name === 'Unclassified'),
  ).toBe(false);
});
