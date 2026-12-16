import {
  BlueData,
  Element,
  GenericScore,
  Instance,
  TimeDuration,
  TrackLayerGroup,
  TuningProcessor,
  prepareClipPlacement,
} from '@blue/data';

export function referencedTuningProcessor(filename: string): TuningProcessor {
  const element = new Element('noteProcessor');
  element.setAttribute('type', 'TuningProcessor');
  element.addElement('scale').setText(filename);
  element.addElement('baseFrequency').setText('440');
  return TuningProcessor.loadFromXML(element);
}

export function createClipWithLibraryScale(filename: string) {
  const data = new BlueData();
  const group = new TrackLayerGroup();
  const track = group.newLayerAt(0);
  data.getScore().push(group);
  const definition = new GenericScore();
  definition.setScoreText('i1 0 1 8.0');
  definition.getNoteProcessorChain().addProcessor(referencedTuningProcessor(filename));
  const item = new Instance();
  item.setLibraryId(data.getSoundObjectLibrary().addObject(definition));
  item.setSoundObject(definition);
  item.setSubjectiveDuration(TimeDuration.beats(1));
  const sceneId = data.getClips().addScene().id;
  data.getClips().setCell(sceneId, {
    kind: 'clip',
    groupId: group.getUniqueId(),
    trackId: track.getUniqueId(),
    id: 'library-scale-clip',
    mode: 'oneShot',
    item,
  });
  return {
    data,
    item,
    placeInScore() {
      const { placements } = prepareClipPlacement(data, { sceneId, startBeat: 0 });
      if (placements.length !== 1) throw new Error('Expected one clip placement');
      placements[0].track.push(placements[0].item);
    },
  };
}
