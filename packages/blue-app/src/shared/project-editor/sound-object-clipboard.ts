import { loadSoundObjectSnapshot } from './snapshot-xml';
import {
  AudioClip,
  Element,
  ObjRefLoadMap,
  ObjRefSaveMap,
  type SoundObjectLibrary,
  type TrackItem,
} from '@blue/data';

export function clipboardLibraryRefs(library?: SoundObjectLibrary): ObjRefLoadMap {
  const refs = new ObjRefLoadMap();
  for (const entry of library?.getEntries() ?? []) refs.register(entry.libraryId, entry.object);
  return refs;
}

export function readClipboardItem(xml: string, refs: ObjRefLoadMap): TrackItem {
  const root = Element.parse(xml);
  return root.getName() === 'audioClip'
    ? AudioClip.loadFromXML(root)
    : loadSoundObjectSnapshot(root, refs);
}

export function clipboardSaveRefs(library: SoundObjectLibrary): ObjRefSaveMap {
  const refs = new ObjRefSaveMap();
  for (const entry of library.getEntries()) refs.seed(entry.object, entry.libraryId);
  return refs;
}
