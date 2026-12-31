// Live @blue/data validates the default and authored scratch fields.
export function scratchPadCases({ add, canonical }) {
  add('Scratch Pad edits preserve text and wrap independently', canonical, {
    scratchPadEdits: [
      { text: '  <voice & 🎵>\n\t日本語\n ' },
      { wordWrapEnabled: false },
      { wordWrapEnabled: false },
      { text: '', wordWrapEnabled: true },
      {},
    ],
  });
  add(
    'Scratch Pad edits retain loaded wrap and replace existing notes',
    canonical.replace(
      /<scratchPadData>[\s\S]*?<\/scratchPadData>/,
      '<scratchPadData><isWordWrapEnabled>false</isWordWrapEnabled><scratchText>Old &amp; odd</scratchText></scratchPadData>',
    ),
    { scratchPadEdits: [{ text: 'Updated notes' }] },
  );
}

export function scratchPadReference(project, edits, load) {
  const state = (p) => ({
    text: p.getScratchPadData().getScratchText(),
    wordWrapEnabled: p.getScratchPadData().isWordWrapEnabled(),
  });
  const before = state(project);
  const scratch = project.getScratchPadData();
  const steps = edits.map((edit) => {
    if (edit.text !== undefined) scratch.setScratchText(edit.text);
    if (edit.wordWrapEnabled !== undefined) scratch.setWordWrapEnabled(edit.wordWrapEnabled);
    return state(project);
  });
  const xml = project.saveToString();
  const reopened = load(xml);
  return { before, steps, xml, reopened: state(reopened) };
}
