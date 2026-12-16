import { BlueData, PolyObject, TimePosition, XmlLoadError, readResourceXml } from '@blue/data';
import type { SoundObject } from '@blue/data';
import { transferProjectEditorIdentities } from '../shared/project-editor/identity';
import { createScoreDocumentSnapshot } from '../shared/project-editor';

/** Compile a library draft in a disposable project, never in the active document. */
export function createLibraryScorePreview(source: BlueData, payloadXml: string, shared = false) {
  const loaded = readResourceXml('soundObject', payloadXml, {
    kind: 'soundObject',
    label: 'Library preview',
  });
  if (!loaded.ok) throw new XmlLoadError(loaded.diagnostics);
  const copy = source.deepCopy('history');
  if (shared) transferProjectEditorIdentities(source, copy);
  const score = copy.getScore();
  const root = new PolyObject(true);
  const object = loaded.value as SoundObject;
  object.setStartTime(TimePosition.beats(0));
  root.newLayerAt(0).push(object);
  // Keep the Track catalog and editor identities for shared routing. The
  // selection projector removes unselected objects without evaluating them.
  if (shared) score.push(root);
  else score.splice(0, score.length, root);
  copy.setLoopRendering(false);
  copy.setRenderStartTime(0);
  const duration = object.getSubjectiveDuration().toBeats(score.getTimeContext());
  if (!Number.isFinite(duration) || duration <= 0)
    throw new Error('Preview requires a positive duration.');
  copy.setRenderEndTime(
    duration + (copy.getMixer().isEnabled() ? copy.getMixer().getExtraRenderTime() : 0),
  );
  const target =
    createScoreDocumentSnapshot(copy).layerGroups.at(-1)?.layers[0]?.items[0]?.editorTarget;
  if (!target) throw new Error('Unable to prepare the library preview.');
  return { data: copy, target };
}
