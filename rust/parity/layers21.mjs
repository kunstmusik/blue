import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const {
  PatternsLayerGroup,
  PolyObject,
  TrackLayer,
  isValidCustomHeight,
  normalizeLayerColor,
  readProjectXml,
  resolveGroupDefaultHeight,
} = referenceRequire('index.js');

export function layerCases({ add, canonical, replace, rejectSubset }) {
  const object = (kind, body) =>
    '<soundObject type="blue.soundObject.' + kind + '">' + body + '</soundObject>';
  const phrase = (pitch) =>
    object(
      'GenericScore',
      '<subjectiveDuration>1</subjectiveDuration><score>i1 0 1 ' + pitch + ' 0.1</score>',
    );
  const place = (body) => replace(canonical, '</soundLayer>', body + '</soundLayer>');
  const append = (xml, body) => replace(xml, '  </score>', body + '  </score>');
  const track = (id, body, flags = '') =>
    '<track name="Layer 1" uniqueId="' + id + '"' + flags + '>' + body + '</track>';
  const tracks = (body) =>
    '<trackLayerGroup name="Tracks" uniqueId="layers-tracks">' +
    '<defaultHeightIndex>1</defaultHeightIndex><tracks>' +
    body +
    '</tracks></trackLayerGroup>';
  const nested = object(
    'PolyObject',
    '<startTime>3</startTime><subjectiveDuration>1</subjectiveDuration><timeBehavior>0</timeBehavior>' +
      '<soundLayer name="Layer 1"><backgroundColor>1193046</backgroundColor>' +
      phrase(510) +
      '</soundLayer>',
  );
  const clip =
    '<audioClip><audioFile>media/held.wav</audioFile><numChannels>2</numChannels>' +
    '<audioDuration>3</audioDuration><start>1</start><duration>2</duration></audioClip>';
  const pattern =
    '<patternsLayerGroup name="Patterns"><patternBeatsLength>2</patternBeatsLength>' +
    '<patternLayers><patternLayer name="Layer 1">' +
    phrase(530) +
    '<patternData>1</patternData></patternLayer></patternLayers></patternsLayerGroup>';
  const mixed = append(
    place(nested).replace(
      '<defaultHeightIndex>0</defaultHeightIndex>',
      '<defaultHeightIndex>2</defaultHeightIndex>',
    ),
    tracks(
      track('layer-events', phrase(520)) +
        track('layer-clip', phrase(540) + clip + phrase(550), ' muted="true"'),
    ) + pattern,
  );
  const sound = [0, 0];
  const inner = [0, 0, 1, 0];
  const event = [1, 0];
  const mixedTrack = [1, 1];
  const patternRow = [2, 0];
  const all = [510, 520, 530, 660];
  const step = (path, op, pitches = all, rejected = false) => ({ path, op, pitches, rejected });
  const patternStudy = pattern
    .replace('<patternBeatsLength>2</patternBeatsLength>', '')
    .replace(
      '</patternLayers>',
      '<patternLayer name="Layer 1">' +
        phrase(570) +
        '<patternData>0</patternData></patternLayer></patternLayers>',
    );
  const cell = (row, index, active = true) => ({ layer: [1, row], index, active });
  const paint = (updates, pitches) => step([1], { type: 'setPatternCells', updates }, pitches);
  const length = (length, pitches) => step([1], { type: 'setPatternBeatsLength', length }, pitches);
  const full = [530, 530, 530, 570, 660];
  add('pattern layer cells and beats across storage blocks', append(canonical, patternStudy), {
    timeline: true,
    layerSteps: [
      paint([cell(0, 15), cell(0, 16), cell(1, 3)], full),
      paint([cell(0, 15, false), cell(0, 15), cell(1, 4096, false)], full),
      length(3, full),
      length(3, full),
      paint([cell(0, 16, false)], [530, 530, 570, 660]),
      paint([cell(0, 0, false), cell(0, 15, false)], [570, 660]),
      paint([cell(1, 4096)], [570, 570, 660]),
      paint([cell(1, 4096, false), cell(1, 3, false)], [660]),
      paint([cell(0, 16)], [530, 660]),
    ],
  });
  add(
    'pattern layer cells empty group length',
    append(canonical, '<patternsLayerGroup name="Empty"><patternLayers/></patternsLayerGroup>'),
    {
      timeline: true,
      layerSteps: [length(7, [660])],
    },
  );
  for (const value of ['0', '-1', '1.5', 'bad', '2147483648']) {
    const label = 'pattern layer cells invalid length ' + value;
    const xml = append(
      canonical,
      pattern.replace('>2</patternBeatsLength>', '>' + value + '</patternBeatsLength>'),
    );
    // The reference accepts safe JS integers. Rust uses the signed 32-bit
    // ceiling, including in its range diagnostic for the other invalid inputs.
    assert.equal(readProjectXml(xml, { kind: 'project', label }).ok, value === '2147483648');
    rejectSubset(label, xml);
  }
  // Creating, editing and clearing the instrument of a Track.
  const code = (text, comment) => ({ ...step(event, undefined, [660]), code: [text, comment] });
  const create = (instrument) => step(event, { type: 'newInstrument', instrument }, [660]);
  const clear = step(event, { type: 'clearInstrument' }, [660]);
  add(
    'track instruments are created, edited and cleared',
    append(canonical, tracks(track('layer-events', ''))),
    {
      timeline: true,
      layerSteps: [
        create('generic'),
        code('outs 0, 0', 'note'),
        clear,
        clear,
        create('python'),
        create('javascript'),
        create('blueX7'),
        create('blueSynthBuilder'),
        code('outs 1, 1', ''),
        clear,
      ],
    },
  );

  const resize = (a, b, rejected = false, second = event) =>
    step(
      sound,
      {
        type: 'setHeights',
        updates: [
          { target: sound, height: a },
          { target: second, height: b },
        ],
      },
      all,
      rejected,
    );
  const reset = { type: 'resetHeights', layers: [sound, event] };
  add('layer height batches and group defaults preserve custom and preset heights', mixed, {
    timeline: true,
    layerSteps: [
      resize(55, 660),
      resize(55, 660),
      resize(22, 21, true),
      resize(22, 661, true),
      resize(22, 44, true, patternRow),
      resize(220, 220),
      resize(22, 198),
      step([0], { type: 'setDefaultHeight', index: 8 }),
      step([1], { type: 'setDefaultHeight', index: 9 }),
      step(event, reset),
      step(sound, reset),
      resize(55, 220),
    ],
  });

  const propagate = { type: 'applyColorToAllClips' };
  const frozen = (color) =>
    object(
      'FrozenSoundObject',
      '<backgroundColor>' +
        color +
        '</backgroundColor><numChannels>2</numChannels>' +
        '<frozenWaveFileName>freeze0.wav</frozenWaveFileName>' +
        phrase(550).replace('<score>', '<backgroundColor>-9</backgroundColor><score>'),
    );
  const frozenRow = (last = '') =>
    place(
      '</soundLayer><soundLayer name="Frozen" muted="true"><backgroundColor>1193046</backgroundColor>' +
        phrase(510) +
        frozen(-8) +
        frozen(-15584170) +
        last,
    );
  const colorFrozen = step([0, 1], propagate, [660]);
  add('layer frozen wrapper color and equal sibling', frozenRow(), {
    timeline: true,
    layerSteps: [colorFrozen, colorFrozen],
  });
  add(
    'layer frozen wrapper before unsupported Instance',
    frozenRow(object('Instance', '<soundObjectReference soundObjectLibraryID="null"/>')),
    {
      timeline: true,
      layerSteps: [{ ...colorFrozen, rejected: true, instanceRefusal: true }],
    },
  );
  // The inner layer stores raw RGB. The same opaque item color must not
  // rewrite XML or create a history entry.
  add(
    'layer context matching opaque item and raw layer RGB are a no-op',
    replace(
      mixed,
      phrase(510),
      phrase(510).replace('<score>', '<backgroundColor>-15584170</backgroundColor><score>'),
    ),
    { timeline: true, layerSteps: [step(inner, propagate)] },
  );
  add('layer context colors only immediate placements or the Pattern source', mixed, {
    timeline: true,
    layerSteps: [
      step(sound, { type: 'setColor', color: 0x193456 }),
      step(sound, propagate),
      step(sound, propagate),
      step(inner, propagate),
      step(event, { type: 'setColor', color: 0x334488 }),
      step(event, propagate),
      step(mixedTrack, { type: 'setColor', color: 0x1a2b3c }),
      step(mixedTrack, propagate),
      step(patternRow, { type: 'setColor', color: 0xffaa2299 }),
      step(patternRow, propagate),
      step(patternRow, propagate),
    ],
  });

  add('layer controls event authority across mixed score families', mixed, {
    timeline: true,
    layerSteps: [
      step(inner, { type: 'rename', name: 'Inner & Layer' }),
      step(inner, { type: 'setColor', color: 0x123456 }),
      step(sound, { type: 'setHeight', height: 55 }),
      step(sound, { type: 'setHeight', height: 220 }),
      step(sound, { type: 'resetHeight' }),
      step(mixedTrack, { type: 'setHeight', height: 220 }),
      step(mixedTrack, { type: 'setColor', color: 0x334488 }),
      step(patternRow, { type: 'setColor', color: 0xffaa2299 }),
      step(patternRow, { type: 'setColor', color: 0x00aa2299 }),
      step(patternRow, { type: 'setHeight', height: 44 }, all, true),
      step(inner, { type: 'setMuted', muted: true }, [520, 530, 660]),
      step(inner, { type: 'setSolo', solo: true }, [520, 530, 660]),
      step(inner, { type: 'setMuted', muted: false }),
      step(patternRow, { type: 'setSolo', solo: true }, [530]),
      step(patternRow, { type: 'setMuted', muted: true }, []),
      step(patternRow, { type: 'setSolo', solo: false }, [510, 520, 660]),
      step(event, { type: 'setSolo', solo: true }, [520]),
    ],
  });

  // With an enabled mixer, the linked channel owns the flags while the
  // unlinked track exposes an unavailable control. Scheduled events stay live.
  const master = canonical.match(/<channel>[\s\S]*?<\/channel>/)[0];
  const source = master
    .replace('<channel>', '<channel association="layer-events">')
    .replace('<name>Master</name>', '<name>Old channel label</name>')
    .replaceAll('fixture-master', 'layer-audio-channel');
  const audio = append(
    canonical.replace('trackLayerMuteSoloMode="event"', 'trackLayerMuteSoloMode="audio"'),
    tracks(
      track('layer-events', phrase(520), ' muted="true"') +
        track('layer-unlinked', phrase(540), ' solo="true"'),
    ),
  )
    .replace('<enabled>false</enabled>', '<enabled>true</enabled>')
    .replace(
      /<channelList listName="Orchestra" list="channels"\s*\/>/,
      '<channelListGroups><channelList listName="Tracks" association="layers-tracks">' +
        source +
        '</channelList></channelListGroups><channelList listName="Orchestra" list="channels"/>',
    );
  const scheduled = [520, 540, 660];
  add('layer controls audio authority for linked and unlinked tracks', audio, {
    timeline: true,
    layerSteps: [
      step(event, { type: 'rename', name: 'Audio & Layer' }, scheduled),
      step(mixedTrack, { type: 'setMuted', muted: true }, scheduled, true),
      step(event, { type: 'setMuted', muted: true }, scheduled),
      step(event, { type: 'setMuted', muted: true }, scheduled),
      step(event, { type: 'setSolo', solo: true }, scheduled),
      step(event, { type: 'setMuted', muted: false }, scheduled),
    ],
  });

  // The header can control a subchannel without promoting it to a source or
  // renaming a bus whose label is also used as a routing destination.
  const bus = source
    .replace('association="layer-events"', 'association="layer-unlinked"')
    .replace('Old channel label', 'Room')
    .replaceAll('layer-audio-channel', 'layer-audio-room');
  const withBus = replace(
    audio,
    '<channelList listName="SubChannels" list="subChannels"/>',
    '<channelList listName="SubChannels" list="subChannels">' + bus + '</channelList>',
  );
  add('layer controls audio authority for a subchannel association', withBus, {
    timeline: true,
    layerSteps: [
      step(mixedTrack, { type: 'setMuted', muted: true }, scheduled),
      step(mixedTrack, { type: 'setSolo', solo: true }, scheduled),
      step(mixedTrack, { type: 'rename', name: 'Track only' }, scheduled),
      step(mixedTrack, { type: 'setMuted', muted: false }, scheduled),
    ],
  });
}

function linkedChannel(mixer, layer) {
  return (
    mixerSource(mixer, layer) ??
    mixer.getSubChannels().find((channel) => channel.getAssociation() === layer.getUniqueId())
  );
}

function mixerSource(mixer, layer) {
  if (!(layer instanceof TrackLayer)) return undefined;
  return mixer
    .getAllSourceChannels()
    .find((channel) => channel.getAssociation() === layer.getUniqueId());
}

function authority(score, mixer, layer) {
  if (
    !(layer instanceof TrackLayer) ||
    !mixer.isEnabled() ||
    score.trackLayerMuteSoloMode !== 'audio'
  )
    return 'event';
  return linkedChannel(mixer, layer) ? 'audio' : 'unlinkedAudio';
}

function layerContents(project) {
  const result = [];
  const score = project.getScore();
  const mixer = project.getMixer();
  function visit(group, path) {
    for (const [index, layer] of group.entries()) {
      const rowPath = [...path, index];
      const muteSoloAuthority = authority(score, mixer, layer);
      const flags = muteSoloAuthority === 'event' ? layer : linkedChannel(mixer, layer);
      result.push({
        path: rowPath,
        name: layer.getName(),
        height: layer.getLayerHeight(),
        defaultHeight:
          group instanceof PatternsLayerGroup
            ? null
            : resolveGroupDefaultHeight(
                group.getDefaultHeightIndex(),
                layer instanceof TrackLayer ? 'track' : 'soundLayer',
              ),
        backgroundColor: normalizeLayerColor(layer.getBackgroundColor()),
        muted: flags?.isMuted() ?? false,
        solo: flags?.isSolo() ?? false,
        muteSoloAuthority,
      });
      const objects = group instanceof PatternsLayerGroup ? [layer.getSoundObject()] : layer;
      for (const [objectIndex, object] of objects.entries()) {
        if (object instanceof PolyObject) visit(object, [...rowPath, objectIndex]);
      }
    }
  }
  for (const [index, group] of score.entries()) visit(group, [index]);
  return result;
}

const instrumentClasses = {
  generic: 'GenericInstrument',
  python: 'PythonInstrument',
  javascript: 'JavaScriptInstrument',
  blueX7: 'BlueX7',
  blueSynthBuilder: 'BlueSynthBuilder',
};

function applyReference(project, { path, op, code }) {
  const score = project.getScore();
  const mixer = project.getMixer();
  let group = score[path[0]];
  for (let depth = 1; depth < path.length - 1; depth += 2) {
    group = group[path[depth]][path[depth + 1]];
  }
  if (op?.type === 'setPatternBeatsLength') {
    group.setPatternBeatsLength(op.length);
    return;
  }
  if (op?.type === 'setPatternCells') {
    for (const {
      layer: [owner, slot],
      index,
      active,
    } of op.updates) {
      assert.equal(score[owner], group);
      group[slot].getPatternData().setPattern(index, active);
    }
    return;
  }
  if (op?.type === 'setDefaultHeight') {
    group.setDefaultHeightIndex(op.index);
    return;
  }
  if (op?.type === 'setHeights' || op?.type === 'resetHeights') {
    // Resolve all root rows before applying any update, including a fixed final row.
    const requested = op.updates ?? op.layers.map((target) => ({ target }));
    const changes = requested.map(({ target: [owner, slot], height }) => {
      const parent = score[owner];
      assert.ok(!(parent instanceof PatternsLayerGroup));
      const row = parent[slot];
      const value =
        height ??
        resolveGroupDefaultHeight(
          parent.getDefaultHeightIndex(),
          row instanceof TrackLayer ? 'track' : 'soundLayer',
        );
      assert.ok(isValidCustomHeight(value));
      return { row, value };
    });
    for (const { row, value } of changes) row.setExplicitHeight(value);
    return;
  }
  const layer = group[path.at(-1)];
  if (code) {
    const [text, comment] = code;
    const instrument = layer.getInstrument();
    instrument.setComment(comment);
    if (instrument.setInstrumentText) instrument.setInstrumentText(text);
    else instrument.setText(text);
    return;
  }
  const mode = authority(score, mixer, layer);
  const channel = mode === 'audio' ? linkedChannel(mixer, layer) : undefined;
  switch (op.type) {
    case 'newInstrument':
      layer.setInstrument(new (referenceRequire('index.js')[instrumentClasses[op.instrument]])());
      return;
    case 'clearInstrument':
      if (layer.getInstrument()) layer.clearInstrument();
      return;
    case 'rename':
      layer.setName(op.name);
      mixerSource(mixer, layer)?.setName(op.name);
      return;
    case 'setMuted':
      assert.notEqual(mode, 'unlinkedAudio');
      (mode === 'audio' ? channel : layer).setMuted(op.muted);
      return;
    case 'setSolo':
      assert.notEqual(mode, 'unlinkedAudio');
      (mode === 'audio' ? channel : layer).setSolo(op.solo);
      return;
    case 'setHeight':
      assert.ok(!(group instanceof PatternsLayerGroup));
      layer.setExplicitHeight(op.height);
      return;
    case 'resetHeight':
      layer.setExplicitHeight(
        resolveGroupDefaultHeight(
          group.getDefaultHeightIndex(),
          layer instanceof TrackLayer ? 'track' : 'soundLayer',
        ),
      );
      return;
    case 'applyColorToAllClips': {
      const items = group instanceof PatternsLayerGroup ? [layer.getSoundObject()] : layer;
      const color = normalizeLayerColor(layer.getBackgroundColor());
      for (const item of items) {
        if (normalizeLayerColor(item.getBackgroundColor()) !== color)
          item.setBackgroundColor(color);
      }
      return;
    }
    case 'setColor':
      layer.setBackgroundColor(op.color);
      return;
    default:
      throw new Error('Unknown layer edit ' + op.type);
  }
}

function capture(project, timelineReference) {
  const xml = project.saveToString();
  // Scripted instruments compile only with a language host.
  const scripted = /blue\.orchestra\.(Python|JavaScript)Instrument/.test(xml);
  return {
    layers: layerContents(project),
    patterns: Array.from(project.getScore())
      .filter((group) => group instanceof PatternsLayerGroup)
      .map((group) => {
        const length = group.getPatternBeatsLength();
        return [
          length,
          Array.from(group, (row) => {
            const data = row.getPatternData();
            const active = data.getPatterns().flatMap((set, index) => (set ? [index] : []));
            return [active, (data.getMaxSelected() + 1) * length];
          }),
        ];
      }),
    timeline: timelineReference(project.getScore()),
    xml,
    csd: scripted ? {} : compilePair(project, () => project.saveToString()),
  };
}

export function layerReference(project, edits, reload, timelineReference) {
  const before = capture(project, timelineReference);
  let previous = before;
  const steps = edits.map((edit) => {
    if (edit.instanceRefusal) {
      // Electron also recolors Instances. Prove the divergence on a copy,
      // retaining the unchanged snapshot for the Rust and WASM refusal.
      assert.ok(edit.rejected);
      const copy = reload(previous.xml);
      const layer = copy.getScore()[edit.path[0]][edit.path[1]];
      const instance = layer.at(-1);
      const color = normalizeLayerColor(layer.getBackgroundColor());
      assert.notEqual(normalizeLayerColor(instance.getBackgroundColor()), color);
      applyReference(copy, edit);
      assert.equal(normalizeLayerColor(instance.getBackgroundColor()), color);
    } else if (edit.rejected)
      assert.throws(() => applyReference(project, edit), undefined, JSON.stringify(edit));
    else applyReference(project, edit);
    const state = capture(project, timelineReference);
    const changed = state.xml !== previous.xml;
    if (edit.rejected) assert.deepEqual(state, previous);
    for (const text of Object.values(state.csd)) {
      const pitches = Array.from(text.matchAll(/^i1\t[^\t]+\t[^\t]+\t(\d+)\t/gm), (event) =>
        Number(event[1]),
      ).sort((a, b) => a - b);
      assert.deepEqual(pitches, edit.pitches, JSON.stringify(edit.op ?? edit.code));
    }
    if (
      edit.op?.type === 'setMuted' &&
      before.layers.some((layer) => layer.muteSoloAuthority === 'audio') &&
      changed
    ) {
      assert.notEqual(state.csd.toCSD, previous.csd.toCSD);
      assert.notEqual(state.csd.toDiskCSD, previous.csd.toDiskCSD);
    }
    previous = state;
    return { changed, ...state };
  });
  const reopened = capture(reload(previous.xml), timelineReference);
  assert.deepEqual(reopened, previous);
  return { before, steps, reopened };
}
