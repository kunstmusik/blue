import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

// TypeScript uses the same public constructors and transfer helpers that
// Electron's UnifiedLibraryProjectAdapter invokes.
export function sharedSoundObjectReference(xml, source, editedScore, linkedStart, copyStart) {
  const {
    BlueData,
    readResourceXml,
    createSharedSoundObjectInstance,
    copySoundObjectForProject,
    transferSoundObjectTiming,
  } = referenceRequire('index.js');
  const project = BlueData.loadFromString(xml);
  const report = readResourceXml('soundObject', source, { kind: 'library', label: 'Shared Study' });
  if (!report.ok) throw new Error(JSON.stringify(report.diagnostics));
  const definition = report.value;
  const id = project.getSoundObjectLibrary().addObject(definition);
  const score = project.getScore();
  const layer = score[0][0];
  const duration = definition.getSubjectiveDuration().toBeats(score.getTimeContext());
  const linked = createSharedSoundObjectInstance(definition, id);
  const independent = copySoundObjectForProject(definition);
  transferSoundObjectTiming(linked, linkedStart, duration);
  transferSoundObjectTiming(independent, copyStart, duration);
  layer.push(linked, independent);
  definition.setScoreText(editedScore);
  const reloaded = BlueData.loadFromString(project.saveToString());
  return compilePair(reloaded, () => reloaded.saveToString());
}
