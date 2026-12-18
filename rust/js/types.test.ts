import { BlueProject, type HostSession, type ProjectBindings } from '@blue/project-wasm';

export async function check(bindings: ProjectBindings, host: HostSession, xml: string) {
  const project = new BlueProject(bindings);
  try {
    if (!project.load(xml, 'test.blue', 'test').ok) throw new Error('Bad input');
    const title: string = project.inspect().title;
    const undo = project.edit({ title });
    project.edit(undo);
    for (const { target } of project.scoreTimeline()[0].layers[0].objects) {
      if (target !== null) project.patch(target, { scoreText: '' });
    }
    for (const { id, text } of project.scoreTargets()) {
      const patch = project.patch(id, { scoreText: text });
      if (patch.revision === project.revision()) project.applyPatch(patch);
    }
    for (const { id, text } of project.instrumentTargets()) {
      if (text !== null) project.patch(null, { instrument: { target: id, text } });
      // @ts-expect-error an instrument edit requires a target
      project.patch(null, { instrument: { text: '' } });
    }
    const csd: string = await project.compile({ openSession: async () => host });
    // @ts-expect-error title must be text
    project.edit({ title: 12 });
    // @ts-expect-error every session must support disposal
    await project.compile({ openSession: () => ({ resolve: host.resolve }) });
    return csd;
  } finally {
    project.close();
  }
}
