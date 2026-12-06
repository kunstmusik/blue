import { mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import {
  AudioClip,
  BlueData,
  GenericInstrument,
  GenericScore,
  Instance,
  TimeBehavior,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
} from '@blue/data';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';

export function createProject(directory) {
  const media = path.join(directory, 'recordings');
  mkdirSync(media);
  const audioFile = path.join(media, 'phrase.wav');
  writeFileSync(audioFile, buildWavBytes(1, 44100, 16, 88200));
  writeFileSync(
    path.join(directory, 'program-settings.json'),
    JSON.stringify({
      appSpecific: {
        fileManagerFavorites: [media],
        fileManagerRootLabels: { [media]: 'Acceptance recordings' },
      },
    }),
  );
  const project = new BlueData();
  const instrument = new GenericInstrument();
  instrument.setText('aout oscili p5, p4\nblueMixerOut aout, aout');
  project.getArrangement().addInstrument(instrument, '1');
  const score = project.getScore();
  score.length = 0;
  const time = score.getTimeContext();
  time.getTempoMap().setTempo(120);
  time.getTempoMap().setEnabled(true);
  score.getTimeState().setSnapEnabled(true);
  score.getTimeState().setZoomIterations(-96);
  function group(name, names) {
    const g = new TrackLayerGroup();
    g.setName(name);
    for (const trackName of names) {
      const track = g.newLayerAt(g.length);
      track.setName(trackName);
      track.setInstrument(instrument.deepCopy());
    }
    score.push(g);
    return g;
  }
  const band = group('Band', ['Drums', 'Bass', 'Hit']);
  group('Other', ['Bass']);
  function phrase(name, beats) {
    const item = new GenericScore();
    item.setName(name);
    item.setScoreText('i1 0 1 440 0.1');
    item.setTimeBehavior(TimeBehavior.NONE);
    item.setSubjectiveDuration(TimeDuration.beats(beats));
    return item;
  }
  const motif = phrase('Transfer motif', 4);
  const libraryId = project.getSoundObjectLibrary().addObject(motif);
  const instance = new Instance();
  instance.setSoundObject(motif);
  instance.setLibraryId(libraryId);
  instance.setName('Score instance');
  instance.setStartTime(TimePosition.beats(4));
  instance.setSubjectiveDuration(TimeDuration.beats(4));
  band[1].push(instance);
  const audio = new AudioClip();
  audio.setName('Score audio');
  audio.setAudioFile(audioFile);
  audio.setAudioDuration(2);
  audio.setNumChannels(1);
  audio.editTiming(time, { kind: 'fitBeats', startSeconds: 0.25, endSeconds: 1.25, beats: 4 });
  audio.setStartTime(TimePosition.beats(0));
  band[0].push(audio);
  const clips = project.getClips();
  const verse = clips.addScene();
  verse.name = 'Verse';
  clips.addScene().name = 'Chorus';
  clips.addScene().name = 'Bridge';
  for (const [index, name, beats] of [
    [0, 'Drum loop', 4],
    [1, 'Bass phrase', 16],
    [2, 'Hit', 1],
  ]) {
    clips.setCell(verse.id, {
      kind: 'clip',
      groupId: band.getUniqueId(),
      trackId: band[index].getUniqueId(),
      id: 'original-' + index,
      mode: index === 2 ? 'oneShot' : 'loop',
      item: phrase(name, beats),
    });
  }
  const file = path.join(directory, 'library-transfers.blue');
  writeFileSync(file, project.saveToString());
  return { file, audioFile, media };
}

export async function seedUserLibrary(page) {
  await page.waitForFunction(
    async () => (await window.blueAPI.getLibraryServiceSnapshot()).phase === 'ready',
  );
  await page.evaluate(async () => {
    const api = window.blueAPI;
    const { sessionId } = await api.getProjectDocument();
    const unwrap = (result) => {
      if (!result.ok) throw new Error(result.error.message);
      return result.value;
    };
    const source = unwrap(
      await api.browseLibraries({
        parent: { scope: 'projectShared', libraryType: 'soundObject', projectSessionId: sessionId },
      }),
    );
    const user = unwrap(
      await api.browseLibraries({ parent: { scope: 'user', libraryType: 'soundObject' } }),
    );
    const motif = source.children.find((node) => node.displayName === 'Transfer motif');
    unwrap(
      await api.copyLibraryTransferToUser(
        {
          kind: 'clipboard',
          source: { kind: 'library', key: motif.key, revision: motif.revision },
        },
        user.parent.nodeId,
      ),
    );
  });
}
