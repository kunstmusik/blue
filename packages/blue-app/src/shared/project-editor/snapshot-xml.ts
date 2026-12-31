import {
  Effect,
  Element,
  loadSoundObjectFromXML,
  XmlLoadError,
  type ObjRefLoadMap,
  type XmlDiagnosticSink,
} from '@blue/data';

// Signed BSB segments survive canonical saves. Every other diagnostic still
// rejects a snapshot. File and library ingress must also report the warning.
export const requireOnlyBsbLineOrderWarnings: XmlDiagnosticSink = (diagnostics) => {
  if (diagnostics.some((d) => d.severity !== 'warning' || d.code !== 'BSB-LINE-ORDER')) {
    throw new XmlLoadError(diagnostics);
  }
};

export function loadEffectSnapshot(xml: string): Effect {
  return Effect.loadFromXML(Element.parse(xml), undefined, requireOnlyBsbLineOrderWarnings);
}

export function loadSoundObjectSnapshot(root: Element, refs?: ObjRefLoadMap) {
  return loadSoundObjectFromXML(root, refs, undefined, requireOnlyBsbLineOrderWarnings);
}
