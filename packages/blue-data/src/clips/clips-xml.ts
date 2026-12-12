import type { BlueData } from '../blue-data';
import { AudioClip } from '../score/audio/audio-clip';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import type { ObjRefLoadMap, ObjRefSaveMap } from '../serialization/obj-ref-map';
import type { XmlLoadContext } from '../serialization/xml-load';
import { Element } from '../serialization/xml-reader';
import { loadSoundObjectFromXML } from '../sound-objects/sound-object-registry';
import { checkShape } from '../utilities/xml';
import {
  Clips,
  assertOwnedClip,
  isClipLaunchMode,
  isClipLaunchQuantization,
  type SceneCell,
  type ClipScene,
} from './clips';
import { assertClipItem } from './clip-copy';

function addressKey(groupId: string, trackId: string): string {
  return JSON.stringify([groupId, trackId]);
}

function indexTrackAddresses(data: BlueData) {
  const order = new Map<string, number>();
  const seenGroups = new Set<string>();
  const ambiguousGroups = new Set<string>();
  for (const layer of data.getScore()) {
    if (!(layer instanceof TrackLayerGroup)) continue;
    const groupId = layer.getUniqueId();
    if (seenGroups.has(groupId)) ambiguousGroups.add(groupId);
    seenGroups.add(groupId);
    for (const track of layer) {
      const key = addressKey(groupId, track.getUniqueId());
      order.set(key, order.has(key) ? -1 : order.size);
    }
  }
  return { order, ambiguousGroups };
}

function requireAttribute(node: Element, name: string, context: XmlLoadContext): string {
  const value = node.getAttribute(name);
  if (value === null || !value.trim())
    throw context.at(node).error({
      code: 'value',
      member: '@' + name,
      value: value ?? '',
      message: 'Missing or blank ' + name + '.',
      recovery: 'Supply the required nonblank attribute in a Clips-aware editor.',
    });
  return value;
}

export function readClips(
  data: BlueData,
  root: Element,
  refs: ObjRefLoadMap,
  context: XmlLoadContext,
): Clips {
  const error = (node: Element, member: string, value: string, message: string) =>
    context.at(node).error({
      code: 'value',
      member,
      value,
      message,
      recovery: 'Correct the scene, Track address or clip in a Clips-aware editor.',
    });
  checkShape(root, ['version', 'launchQuantization', 'launchMode'], ['scene'], context, ['scene']);
  const version = requireAttribute(root, 'version', context);
  if (version !== '1') throw error(root, '@version', version, 'Unsupported Clips version.');
  const clips = new Clips();
  const grid = root.getAttribute('launchQuantization');
  if (grid !== null) {
    if (!isClipLaunchQuantization(grid))
      throw error(root, '@launchQuantization', grid, 'Unsupported clip launch quantization.');
    clips.launchQuantization = grid;
  }
  const launchMode = root.getAttribute('launchMode');
  if (launchMode !== null) {
    if (!isClipLaunchMode(launchMode))
      throw error(root, '@launchMode', launchMode, 'Unsupported clip launch mode.');
    clips.launchMode = launchMode;
  }
  const { order, ambiguousGroups } = indexTrackAddresses(data);
  const scenes = new Set<string>(),
    clipIds = new Set<string>();
  for (const row of root.getElements()) {
    checkShape(row, ['id', 'name', 'color'], ['stop', 'clip'], context, ['stop', 'clip']);
    const id = requireAttribute(row, 'id', context),
      name = requireAttribute(row, 'name', context);
    const color = requireAttribute(row, 'color', context);
    if (scenes.has(id)) throw error(row, '@id', id, 'Duplicate scene ID.');
    if (!/^#[0-9a-f]{6}$/i.test(color))
      throw error(row, '@color', color, 'Expected six RGB hex digits after #.');
    scenes.add(id);
    const scene: ClipScene = { id, name, color: color.toLowerCase(), cells: [] };
    const addresses = new Set<string>();
    for (const node of row.getElements()) {
      const stop = node.getName() === 'stop';
      checkShape(
        node,
        stop ? ['groupId', 'trackId'] : ['id', 'groupId', 'trackId', 'mode'],
        stop ? [] : ['soundObject', 'audioClip'],
        context,
      );
      const groupId = requireAttribute(node, 'groupId', context),
        trackId = requireAttribute(node, 'trackId', context);
      if (ambiguousGroups.has(groupId))
        throw error(node, '@groupId', groupId, `Ambiguous root Track group ID '${groupId}'.`);
      const address = addressKey(groupId, trackId);
      if ((order.get(address) ?? -1) < 0)
        throw error(node, '@trackId', address, 'Track address is missing or ambiguous.');
      if (addresses.has(address))
        throw error(node, '@trackId', address, 'Duplicate Track address within this scene.');
      addresses.add(address);
      if (stop) {
        scene.cells.push({ kind: 'stop', groupId, trackId });
        continue;
      }
      const clipId = requireAttribute(node, 'id', context),
        mode = requireAttribute(node, 'mode', context);
      if (clipIds.has(clipId)) throw error(node, '@id', clipId, 'Duplicate clip ID.');
      if (mode !== 'oneShot' && mode !== 'loop')
        throw error(node, '@mode', mode, 'Expected oneShot or loop.');
      clipIds.add(clipId);
      const payloads = [...node.getElements()];
      if (payloads.length !== 1)
        throw error(
          node,
          'payload',
          String(payloads.length),
          'A clip requires exactly one payload.',
        );
      const payload = payloads[0]!;
      const item =
        payload.getName() === 'audioClip'
          ? AudioClip.loadFromXML(payload, context)
          : loadSoundObjectFromXML(payload, refs, context);
      const start = item.getStartTime().toBeats(data.getScore().getTimeContext());
      if (start !== 0)
        throw error(
          payload.getElement('startTime') ?? payload,
          'startTime',
          String(start),
          'The outer clip start must be zero.',
        );
      const duration = item.getSubjectiveDuration().toBeats(data.getScore().getTimeContext());
      if (!Number.isFinite(duration) || duration <= 0) {
        throw error(
          payload.getElement('subjectiveDuration') ?? payload.getElement('duration') ?? payload,
          'subjectiveDuration',
          String(duration),
          'A clip needs a finite positive duration.',
        );
      }
      if (item instanceof AudioClip && !item.getAudioFile().trim()) {
        throw error(
          payload.getElement('audioFile') ?? payload,
          'audioFile',
          item.getAudioFile(),
          'An audio clip needs a nonblank file path.',
        );
      }
      try {
        assertClipItem(data, item);
      } catch (cause) {
        throw error(
          payload,
          'payload',
          payload.getAttribute('type') ?? payload.getName(),
          cause instanceof Error ? cause.message : String(cause),
        );
      }
      scene.cells.push({ kind: 'clip', id: clipId, groupId, trackId, mode, item });
    }
    clips.scenes.push(scene);
  }
  return clips;
}

export function writeClips(data: BlueData, refs: ObjRefSaveMap): Element {
  const root = new Element('clips');
  root.setAttribute('version', '1');
  const grid = data.getClips().launchQuantization;
  if (!isClipLaunchQuantization(grid)) throw new Error('Unsupported clip launch quantization.');
  if (grid !== '1 bar') root.setAttribute('launchQuantization', grid);
  const launchMode = data.getClips().launchMode;
  if (!isClipLaunchMode(launchMode)) throw new Error('Unsupported clip launch mode.');
  if (launchMode !== 'triggerFromStart') root.setAttribute('launchMode', launchMode);
  const { order, ambiguousGroups } = indexTrackAddresses(data);
  function ordinal(cell: SceneCell): number {
    if (ambiguousGroups.has(cell.groupId))
      throw new Error(`Ambiguous root Track group ID '${cell.groupId}'.`);
    const index = order.get(addressKey(cell.groupId, cell.trackId));
    if (index === undefined || index < 0)
      throw new Error('Missing or ambiguous Clips Track address.');
    return index;
  }
  const sceneIds = new Set<string>();
  const clipIds = new Set<string>();
  for (const scene of data.getClips().scenes) {
    if (
      !scene.id.trim() ||
      sceneIds.has(scene.id) ||
      !scene.name.trim() ||
      !/^#[0-9a-f]{6}$/i.test(scene.color)
    ) {
      throw new Error('A scene requires a unique ID, nonblank name, and RGB color.');
    }
    sceneIds.add(scene.id);
    const row = root.addElement('scene');
    row.setAttribute('id', scene.id);
    row.setAttribute('name', scene.name);
    row.setAttribute('color', scene.color.toLowerCase());
    const cells = scene.cells
      .map((cell) => ({ cell, order: ordinal(cell) }))
      .sort((a, b) => a.order - b.order);
    let previous = -1;
    for (const { cell, order: index } of cells) {
      if (index === previous) throw new Error('Duplicate Clips Track address in a scene.');
      previous = index;
      if (cell.kind !== 'stop' && cell.kind !== 'clip')
        throw new Error('Unsupported Clips cell kind.');
      const node = row.addElement(cell.kind);
      node.setAttribute('groupId', cell.groupId);
      node.setAttribute('trackId', cell.trackId);
      if (cell.kind === 'clip') {
        if (
          !cell.id.trim() ||
          clipIds.has(cell.id) ||
          (cell.mode !== 'oneShot' && cell.mode !== 'loop')
        ) {
          throw new Error('Clips require unique IDs and either oneShot or loop mode.');
        }
        clipIds.add(cell.id);
        assertOwnedClip(data, cell);
        node.setAttribute('id', cell.id);
        node.setAttribute('mode', cell.mode);
        node.addElement(cell.item.saveAsXML(refs));
      }
    }
  }
  return root;
}
