import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { referenceRequire } from './reference-build.mjs';

const { Channel, Send } = referenceRequire('index.js');
const { buildStandardCSD } = referenceRequire('blue-data/csd-policy.js');
const { mixerSubChannelAlias } = referenceRequire('mixer/mixer.js');
const { sortSubChannelsForRendering } = referenceRequire('mixer/mute-solo-policy.js');

export function meterCases({ add, sparse, replace }) {
  const insertStudy = readFileSync(
    new URL('../crates/blue-data/tests/mixer-insert-study.blue', import.meta.url),
    'utf8',
  );
  const stereo = insertStudy
    .replace('<mixer>', '<mixer><enableMeters>false</enableMeters>')
    .replace('<score>', '<score trackLayerMuteSoloMode="audio">')
    .replace(
      '<channelList list="channels">',
      '<channelListGroups><channelList listName="Tracks" association="meter-tracks">' +
        '<channel association="meter-track-a"><name>1</name></channel>' +
        '<channel association="meter-track-b"><name>1</name></channel>' +
        '</channelList></channelListGroups><channelList list="channels">',
    )
    .replace(
      '\n  </score>',
      '<trackLayerGroup name="Tracks" uniqueId="meter-tracks"><tracks>' +
        '<track name="1" uniqueId="meter-track-a" muted="true"/>' +
        '<track name="1" uniqueId="meter-track-b"/>' +
        '</tracks></trackLayerGroup></score>',
    );
  add('meters stereo with gated dry path, active send and parameterized effects', stereo, {
    meters: { nchnls: 2, wet: true },
  });
  for (const nchnls of [1, 4]) {
    const lanes = Array.from({ length: nchnls }, (_, i) => 'aout * ' + (i + 1));
    add(
      'meters ' + nchnls + ' output lanes',
      replace(sparse, 'outs aout, aout', 'blueMixerOut ' + lanes.join(', '))
        .replace('<channels>2', '<channels>' + nchnls)
        .replace('<diskChannels>2', '<diskChannels>' + nchnls)
        .replace(
          '<score>',
          '<mixer><enabled>true</enabled><enableMeters>true</enableMeters></mixer><score>',
        ),
      { meters: { nchnls } },
    );
  }
  add(
    'meters disabled mixer suppresses requested taps',
    replace(
      insertStudy,
      '<enabled>true</enabled>',
      '<enabled>false</enabled><enableMeters>true</enableMeters>',
    ),
    { meters: { nchnls: 2 } },
  );
  add('meters colliding prefixes reverse return processing', insertStudy, {
    meters: { nchnls: 2, collision: true },
  });
}

export function prepareMeterFixture(project, { wet, collision }) {
  const mixer = project.getMixer();
  const returns = mixer.getSubChannels();
  if (mixer.getChannels().length === 0) {
    const source = new Channel();
    source.setName('1');
    source.setOutChannel('Lanes');
    mixer.getChannels().push(source);
    const bus = new Channel();
    bus.setName('Lanes');
    returns.push(bus);
  }
  if (wet) {
    mixer.setPanningEnabled(true);
    const source = mixer.getChannels()[0];
    source.setPan(0.25);
    const bus = returns[0];
    bus.setSolo(true);
    mixer.getAllSourceChannels()[1].setOutChannel(bus.getName());
    bus.setOutChannel('Final FX');
    const final = new Channel();
    final.setName('Final FX');
    returns.unshift(final);
    const send = new Send();
    send.setSendChannel('Bus');
    send.setLevel(0.25);
    send.getLevelParameter().setUniqueId('fixture-meter-send');
    source.getPreEffects().push(send);
    // A plain assignment writer resolves the first of three identical captions.
    // Feed distinct known signals into all three inputs so the muted track and
    // solo-excluded dry output cannot pass a readback check by being empty.
    project
      .getArrangement()
      .getInstrument(0)
      .setText(
        [
          'aTone poscil 0.16, 440',
          'blueMixerOut aTone, aTone',
          'ga_bluemix_1_0 += aTone * 0.25',
          'ga_bluemix_1_1 += aTone * 0.125',
          'ga_bluemix_2_0 += aTone',
          'ga_bluemix_2_1 += aTone * 0.5',
        ].join('\n'),
      );
    project.getGlobalOrcSco().setGlobalSco('t 0 132');
  }
  if (collision) {
    const first = returns[0];
    const second = new Channel();
    const prefix = 'é'.repeat(14);
    first.setName(prefix + ' A');
    second.setName(prefix + ' B');
    second.setOutChannel(first.getName());
    returns.push(second);
    project
      .getArrangement()
      .getInstrument(0)
      .setText(
        'aTone poscil 0.16, 440\n' +
          `blueMixerOut "${first.getName()}", aTone, aTone * 0.5\n` +
          `blueMixerOut "${second.getName()}", aTone * 0.25, aTone * 0.125`,
      );
  }

  // The fixture constructor fills IDs once. Subsequent comparisons use its
  // canonical XML, including the same pre-existing effect parameter IDs.
  [...mixer.getAllSourceChannels(), ...returns, mixer.getMaster()].forEach((strip, index) => {
    [
      strip.getLevelParameter(),
      strip.getPanParameter(),
      strip.getPanWidthParameter(),
      strip.getDualPanLeftParameter(),
      strip.getDualPanRightParameter(),
    ].forEach((parameter, slot) => parameter.setUniqueId(`meter-${index}-${slot}`));
  });
  return project.saveToString();
}

function compactRender({ csdText, meterBindingMap }) {
  return meterBindingMap ? { csdText, meterBindingMap: portableMap(meterBindingMap) } : { csdText };
}

export function portableMap({ entries, nchnls }) {
  return {
    entries: entries.map(({ kind, csdKey, displayName, channelIndex }) => ({
      kind,
      csdKey,
      displayName,
      ...(channelIndex !== undefined && { channelIndex }),
    })),
    nchnls,
  };
}

function meterLanes({ entries, nchnls }) {
  return entries.flatMap(({ kind, csdKey, displayName }) =>
    Array.from({ length: nchnls }, (_, lane) => {
      const signal =
        kind === 'source'
          ? 'ga_bluemix_' + csdKey
          : 'ga_bluesub_' + (kind === 'sub' ? mixerSubChannelAlias(displayName) : 'Master');
      return { suffix: `${csdKey}_${lane}`, signal: `${signal}_${lane}` };
    }),
  );
}

export function verifyTaps(csd, map, label) {
  const sources = new Map(
    Array.from(
      csd.matchAll(/kMeter_power_(\d+) downsamp (\S+) \* \2, ksmps/g),
      ([, id, signal]) => [id, signal],
    ),
  );
  const expected = meterLanes(map);
  const owners = new Map(expected.map(({ suffix, signal }) => [suffix, signal]));
  assert.equal(owners.size, expected.length, label + ' unique strip lanes');
  assert.equal(sources.size, expected.length, label + ' tap count');
  assert.ok(csd.includes('kMeterWindow = sr / 30'), label + ' time window');
  assert.ok(csd.includes('kMeterBlocks = kMeterSamples / ksmps'), label + ' block count');
  for (const kind of ['rms', 'peak']) {
    const prefix = 'bm_meter_' + kind + '_';
    const declarations = Array.from(
      csd.matchAll(/chn_k\s+"(bm_meter_[^"]+)", 2/g),
      ([, name]) => name,
    );
    assert.deepEqual(
      declarations.filter((name) => name.startsWith(prefix)),
      expected.map(({ suffix }) => prefix + suffix),
      label + ' ordered ' + kind + ' declarations',
    );
    const taps = Array.from(
      csd.matchAll(new RegExp(`chnset kMeter_${kind}_(\\d+), "${prefix}([^"]+)"`, 'g')),
      ([, id, suffix]) => [suffix, sources.get(id)],
    );
    assert.equal(taps.length, expected.length, label + ' ' + kind + ' tap count');
    assert.deepEqual(new Map(taps), owners, label + ' ' + kind + ' signal owners');
  }
  for (const [id, signal] of sources) {
    assert.ok(csd.includes(`kMeter_rms_${id} = sqrt(kMeter_sum_${id} / kMeterBlocks)`), label);
    assert.ok(csd.includes(`kMeter_peak_${id} maxk ${signal}, kMeterTrig, 1`), label);
  }
}

function fixReferenceCollision(result, mixer, label) {
  const stored = [...mixer.getSubChannels()];
  assert.equal(stored.length, 2, label);
  assert.deepEqual(sortSubChannelsForRendering(stored), [...stored].reverse(), label);
  const [first, second] = result.meterBindingMap.entries.filter(({ kind }) => kind === 'sub');
  assert.deepEqual(
    [first.displayName, second.displayName],
    stored.map((c) => c.getName()),
    label,
  );
  assert.equal(Buffer.byteLength(first.csdKey), 42, label);
  assert.equal(second.csdKey, first.csdKey.slice(0, -2) + '_2', label);

  // TypeScript assigns declarations and bindings in stored order and the taps
  // in processing order. Require the reproduced swap, then correct only the
  // two affected returns' chnset destinations for the full byte comparison.
  const swaps = new Map([
    [first.csdKey, second.csdKey],
    [second.csdKey, first.csdKey],
  ]);
  const original = result.csdText;
  const swapped = {
    ...result.meterBindingMap,
    entries: result.meterBindingMap.entries.map((entry) => ({
      ...entry,
      csdKey: swaps.get(entry.csdKey) ?? entry.csdKey,
    })),
  };
  const tapOwners = meterLanes(swapped);
  for (const { suffix, signal } of tapOwners) {
    const [power] = original.matchAll(
      new RegExp(`kMeter_power_(\\d+) downsamp ${signal} \\*`, 'g'),
    );
    assert.ok(power, label + ' reference tap signal');
    for (const kind of ['rms', 'peak'])
      assert.ok(
        original.includes(`chnset kMeter_${kind}_${power[1]}, "bm_meter_${kind}_${suffix}"`),
        label,
      );
  }
  let corrections = 0;
  result.csdText = original.replace(
    /(chnset kMeter_(?:rms|peak)_\d+, "bm_meter_(?:rms|peak)_)([^"]+)_(\d+)"/g,
    (line, opcode, key, lane) => {
      const replacement = swaps.get(key);
      if (!replacement) return line;
      corrections++;
      return `${opcode}${replacement}_${lane}"`;
    },
  );
  assert.equal(corrections, 4 * result.meterBindingMap.nchnls, label);
}

export function withoutMetering(csd) {
  return csd
    .replace(/^[\t ]*chn_k\s+"bm_meter_[^"]+", 2\n/gm, '')
    .replace(/^[\t ]*kMeterSamples init 0\n(?:[^\n]*\n){9}/gm, '')
    .replace(/^[\t ]*kMeter_sum_\d+ init 0\n(?:[^\n]*\n){9}/gm, '');
}

export function meterReference(p, options, playback) {
  const enabled = p.getMixer().isEnabled();
  const render = (emit) => ({
    realtime: compactRender(buildStandardCSD(p, 'realtime', undefined, emit)),
    disk: compactRender(buildStandardCSD(p, 'disk', undefined, emit)),
    realtimePlayback: playback(p.toRealtimePlaybackCSD(undefined, emit), p),
    blueLive: playback(p.toBlueLiveCSD(undefined, emit), p),
  });
  const defaults = {
    realtime: { csdText: p.toCSD() },
    disk: { csdText: p.toDiskCSD() },
    realtimePlayback: playback(p.toRealtimePlaybackCSD(), p),
    blueLive: playback(p.toBlueLiveCSD(), p),
  };
  const xml = p.saveToString();
  const ordinary = render(false);
  assert.deepEqual(ordinary, defaults);
  const metered = render(true);
  for (const [profile, result] of Object.entries(metered)) {
    const label = profile + ' / ' + p.getProjectProperties().title;
    if (!enabled || profile === 'disk') {
      assert.equal(result.meterBindingMap, undefined, label);
      assert.doesNotMatch(result.csdText, /bm_meter_|kMeter/, label);
      assert.deepEqual(result, ordinary[profile], label);
      continue;
    }
    if (options.collision) fixReferenceCollision(result, p.getMixer(), label);
    const { csdText, meterBindingMap, ...bindings } = result;
    assert.equal(meterBindingMap.nchnls, options.nchnls, label);
    verifyTaps(csdText, meterBindingMap, label);
    assert.deepEqual(
      { csdText: withoutMetering(csdText), ...bindings },
      ordinary[profile],
      label + ' instrumentation-only difference',
    );
    if (options.wet) {
      assert.equal(
        meterBindingMap.entries.filter((entry) => entry.displayName === '1').length,
        3,
        label,
      );
      if (profile === 'realtimePlayback') {
        assert.match(csdText, /t 0 132\n/, label + ' tempo');
        const gates = result.mixerGateBindings.gates;
        assert.equal(
          gates.find(({ locator }) => locator.association === 'meter-track-a').initial,
          0,
          label,
        );
        assert.equal(
          gates.find(({ locator }) => locator.association === 'meter-track-b').initial,
          1,
          label,
        );
        assert.equal(
          gates.find(({ locator }) => locator.entryIdentity === 'output:meter-2-0').initial,
          0,
          label,
        );
        assert.equal(
          gates.find(({ locator }) => locator.entryIdentity === 'send:fixture-meter-send').initial,
          1,
          label,
        );
      }
    }
  }
  assert.equal(p.saveToString(), xml);
  return { ordinary, metered };
}
