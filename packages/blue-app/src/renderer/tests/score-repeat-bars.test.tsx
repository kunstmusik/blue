import { BlueData, GenericScore, PatternObject, TimeBehavior, TimeDuration } from '@blue/data';
import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it } from 'vite-plus/test';
import { createBarRendererForSoundObject } from '../../shared/project-editor/snapshot-score';
import { RenderBar } from '../components/workbench/panels/score/bar-renderers/renderer-registry';

it.each([GenericScore, PatternObject])(
  'draws paired repeat marks for %s at each repeat boundary',
  (ObjectType) => {
    const object = new ObjectType();
    const context = new BlueData().getScore().getTimeContext();
    object.setRepeatPoint(TimeDuration.beats(4));
    for (const behavior of [TimeBehavior.REPEAT, TimeBehavior.REPEAT_CLASSIC, TimeBehavior.SCALE]) {
      object.setTimeBehavior(behavior);
      const markup = renderToStaticMarkup(
        <RenderBar
          selected={false}
          pixelsPerBeat={20}
          rowHeight={40}
          durationBeats={10}
          item={{
            barRenderer: createBarRendererForSoundObject(object, context),
            objectId: 'bar',
            objectType: ObjectType.name,
            name: 'bar',
            startBeats: 0,
            durationBeats: 10,
            startTimeBase: 'beats',
            durationTimeBase: 'beats',
            backgroundColor: 0xff334455,
            isContainer: false,
            editorTarget: {
              selectionId: 'bar',
              selectedObjectType: ObjectType.name,
              editorObjectType: ObjectType.name,
              ownerKind: 'timeline',
              displayContext: 'timeline',
            },
          }}
        />,
      );
      expect(markup.match(/<polygon/g) ?? []).toHaveLength(behavior === TimeBehavior.SCALE ? 0 : 4);
      if (behavior !== TimeBehavior.SCALE) {
        expect(markup).toContain('left:75px');
        expect(markup).toContain('left:155px');
      }
    }
  },
);
