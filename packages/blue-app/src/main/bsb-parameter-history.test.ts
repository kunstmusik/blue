import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it, vi } from 'vite-plus/test';
import { BlueData, BlueSynthBuilder, Element } from '@blue/data';
import { ProjectSession } from './project-session';
import { ProjectHistory } from './project-history';
import { FakePublicationRecorder, MockHistoryContext } from './project-history-test-support';

describe('BSB parameter history', () => {
  it('keeps randomized widget and parameter values together through undo and redo', async () => {
    const bsb = BlueSynthBuilder.loadFromXML(
      Element.parse(`<instrument type="blue.orchestra.BlueSynthBuilder">
        <name>Randomized</name>
        <instrumentText>a1 init &lt;gain&gt;</instrumentText>
        <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="gain-widget">
          <objectName>gain</objectName><minimum>0</minimum><maximum>1</maximum><value>0.2</value><automationAllowed>true</automationAllowed>
        </bsbObject></graphicInterface>
        <parameterList>
          <parameter uniqueId="orphan-id" name="orphan" min="0" max="2" bdresolution="0.0100" automationEnabled="true"><line min="0" max="2" bdresolution="0.0100" version="2"><linePoint x="0" y="1"/></line></parameter>
          <parameter uniqueId="gain-id" name="gain" min="0" max="1" automationEnabled="false" value="0.2"/>
        </parameterList>
      </instrument>`),
    );
    const data = new BlueData();
    data.getArrangement().addInstrument(bsb, 'bsb-id');
    const session = new ProjectSession();
    session.replace(data, join(tmpdir(), 'bsb-randomize-history.blue'));
    const recorder = new FakePublicationRecorder();
    const history = new ProjectHistory({
      session,
      publishUpdated: (event) => recorder.record(event),
    });
    const context = new MockHistoryContext('bsb-randomize-history');
    const documentId = session.read().documentId!;
    const current = () =>
      session.read().data!.getArrangement().getInstrumentById('bsb-id') as BlueSynthBuilder;
    const value = () =>
      current()
        .getParameters()
        .find((parameter) => parameter.getName() === 'gain')!
        .getFixedValue();
    history.checkpointSave();
    const originalXml = session.read().data!.saveToString();
    const random = vi.spyOn(Math, 'random').mockReturnValue(0.75);
    try {
      const commit = await history.commit(
        context.nextCommitRequest(
          documentId,
          session.read().revision,
          'Randomize Blue Synth Builder Interface',
          [
            {
              orchestra: {
                type: 'updateInstrument',
                assignmentId: 'bsb-id',
                patch: { bsbInterface: { type: 'randomize' } },
              },
            },
          ],
        ),
      );
      expect(commit.status).toBe('committed');
    } finally {
      random.mockRestore();
    }
    expect(current().getGraphicInterface().findWidgetById('gain-widget')!.value).toBe(0.75);
    expect(value()).toBe(0.75);
    expect(session.read().data!.toCSD()).toContain('gk_blue_auto1 init 0.75');
    expect(
      current()
        .getParameters()
        .find((parameter) => parameter.getName() === 'orphan')
        ?.getUniqueId(),
    ).toBe('orphan-id');
    expect(history.isDirty()).toBe(true);
    const editedXml = session.read().data!.saveToString();
    expect(
      (await history.undo(context.nextUndoRequest(documentId, session.read().revision))).status,
    ).toBe('committed');
    expect(session.read().data!.saveToString()).toBe(originalXml);
    expect(value()).toBe(0.2);
    expect(history.isDirty()).toBe(false);
    expect(
      (await history.redo(context.nextRedoRequest(documentId, session.read().revision))).status,
    ).toBe('committed');
    expect(session.read().data!.saveToString()).toBe(editedXml);
    expect(value()).toBe(0.75);
    expect(history.isDirty()).toBe(true);
    expect(recorder.events).toHaveLength(3);
  });

  it('deletes only the selected widget mapping and restores accepted parameters on undo and redo', async () => {
    const bsb = BlueSynthBuilder.loadFromXML(
      Element.parse(`<instrument type="blue.orchestra.BlueSynthBuilder">
      <name>History</name>
      <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="gain-widget">
        <objectName>gain</objectName><minimum>0</minimum><maximum>1</maximum><value>0.5</value><automationAllowed>true</automationAllowed>
      </bsbObject></graphicInterface>
      <parameterList>
        <parameter uniqueId="orphan-id" name="orphan" min="0" max="2" bdresolution="0.0100" automationEnabled="true"><line min="0" max="2" bdresolution="0.0100" version="2"><linePoint x="0" y="1"/></line></parameter>
        <parameter uniqueId="gain-id" name="gain" min="0" max="1" automationEnabled="true"><line min="0" max="1" version="2"><linePoint x="0" y="0.5"/></line></parameter>
      </parameterList>
    </instrument>`),
    );
    const data = new BlueData();
    data.getArrangement().addInstrument(bsb, 'bsb-id');
    const session = new ProjectSession();
    session.replace(data, join(tmpdir(), 'bsb-parameter-history.blue'));
    const recorder = new FakePublicationRecorder();
    const history = new ProjectHistory({
      session,
      publishUpdated: (event) => recorder.record(event),
    });
    const context = new MockHistoryContext('bsb-parameter-history');
    const documentId = session.read().documentId!;
    const current = () =>
      session.read().data!.getArrangement().getInstrumentById('bsb-id') as BlueSynthBuilder;
    history.checkpointSave();
    const baseline = session.read().data!.saveToString();
    const parameterIds = () =>
      current()
        .getParameters()
        .map((parameter) => parameter.getUniqueId());
    expect(parameterIds()).toEqual(['orphan-id', 'gain-id']);
    expect(history.isDirty()).toBe(false);

    const rejected = await history.commit(
      context.nextCommitRequest(documentId, session.read().revision, 'Rename widget', [
        {
          orchestra: {
            type: 'updateInstrument',
            assignmentId: 'bsb-id',
            patch: {
              bsbInterface: {
                type: 'updateWidgetProperties',
                widgetId: 'gain-widget',
                properties: { objectName: 'orphan', x: 40 },
              },
            },
          },
        },
      ]),
    );
    expect(rejected.status).toBe('invalid');
    expect(session.read().data!.saveToString()).toBe(baseline);
    expect(session.read().revision).toBe(0);
    expect(history.isDirty()).toBe(false);
    expect(history.read().canUndo).toBe(false);
    expect(recorder.events).toHaveLength(0);

    const commit = await history.commit(
      context.nextCommitRequest(documentId, session.read().revision, 'Remove widget', [
        {
          orchestra: {
            type: 'updateInstrument',
            assignmentId: 'bsb-id',
            patch: { bsbInterface: { type: 'removeWidget', widgetId: 'gain-widget' } },
          },
        },
      ]),
    );
    expect(commit.status).toBe('committed');
    expect(parameterIds()).toEqual(['orphan-id']);
    expect(history.isDirty()).toBe(true);
    const edited = session.read().data!.saveToString();
    expect(edited).toContain('bdresolution="0.0100"');

    const undo = await history.undo(context.nextUndoRequest(documentId, session.read().revision));
    expect(undo.status).toBe('committed');
    expect(session.read().data!.saveToString()).toBe(baseline);
    expect(parameterIds()).toEqual(['orphan-id', 'gain-id']);
    expect(current().getGraphicInterface().findWidgetById('gain-widget')).not.toBeNull();
    expect(history.isDirty()).toBe(false);

    const redo = await history.redo(context.nextRedoRequest(documentId, session.read().revision));
    expect(redo.status).toBe('committed');
    expect(session.read().data!.saveToString()).toBe(edited);
    expect(parameterIds()).toEqual(['orphan-id']);
    expect(history.isDirty()).toBe(true);
    expect(recorder.events).toHaveLength(3);
  });
});
