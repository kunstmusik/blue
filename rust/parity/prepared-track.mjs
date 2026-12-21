// Compare the prepared reader event with Electron's live compiler. Rust keeps
// the authorized source outside the CSD and lets the native host encode its
// private staged filename when it publishes the event.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { referenceRequire } from './reference-build.mjs';

const { prepareSharedScore } = referenceRequire('score/runtime-score.js');

export function preparedTrackCases({ add }) {
  const xml = readFileSync(
    new URL('../fixtures/scheduled-track-media.blue', import.meta.url),
    'utf8',
  );
  const excerpt = readFileSync(
    new URL('../fixtures/scheduled-track-excerpt.blue', import.meta.url),
    'utf8',
  );
  const stereo = {
    kind: 'audio',
    path: '/verified/source.wav',
    channels: 2,
    sampleRate: 32000,
    frames: 9600,
  };
  add('prepared Track media selected range', xml, { preparedTrackMedia: stereo });
  add(
    'prepared Track media linked mixer and loop seek',
    xml
      .replace('<enabled>false</enabled>', '<enabled>true</enabled>')
      .replace('<looping>false</looping>', '<looping>true</looping>')
      .replace('<fileStart>0.125', '<fileStart>0.625'),
    { preparedTrackMedia: stereo },
  );
  add(
    'prepared Track media mono at fixed tempo',
    xml
      .replace('<numChannels>2', '<numChannels>1')
      .replace('<renderStartTime>1.25', '<renderStartTime>1')
      .replace(
        '<arrangement/>',
        '<arrangement/><globalOrcSco><globalSco>t 0 120</globalSco></globalOrcSco>',
      ),
    { preparedTrackMedia: { ...stereo, channels: 1 } },
  );
  add('prepared Track excerpt with nonzero entry and bounded source end', excerpt, {
    preparedTrackMedia: { ...stereo, frames: 32_000 },
  });
  add(
    'prepared Track excerpt with fixed Score tempo and second-authored onset',
    excerpt
      .replace(
        '<startTime>1</startTime>',
        '<startTime type="SECONDS"><totalSeconds>0.5</totalSeconds></startTime>',
      )
      .replace(
        '<trackLayerGroup',
        '<timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext><trackLayerGroup',
      )
      .replace(
        '<audioTiming',
        '<fadeInType>Slow</fadeInType><fadeOutType>Fast</fadeOutType><audioTiming',
      ),
    { preparedTrackMedia: { ...stereo, frames: 32_000 } },
  );
  add(
    'prepared Track excerpt rounds reader seconds independently of note beats',
    excerpt
      .replaceAll('48000', '44100')
      .replace('<renderStartTime>1.25', '<renderStartTime>1')
      .replace('<renderEndTime>1.625', '<renderEndTime>3')
      .replace('<totalSeconds>0.503', '<totalSeconds>0.625')
      .replace('endSeconds="0.628"', 'endSeconds="0.75"')
      .replace(
        '<trackLayerGroup',
        '<timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="97"/></tempoMap></timeContext><trackLayerGroup',
      ),
    { preparedTrackMedia: { ...stereo, frames: 32_000 } },
  );
}

export function preparedTrackReference(project, { path, channels, sampleRate, frames }) {
  const authored = 'source.wav';
  const score = prepareSharedScore(project, {
    layoutManifest: {
      observations: new Map([
        [
          authored,
          { filePath: authored, channels, sampleRate, frameCount: frames, status: 'verified' },
        ],
      ]),
      playbackPaths: new Map([[authored, path]]),
    },
  });
  assert.ok(score.eligible, score.reason);
  assert.equal(score.events.length, 1);
  const [row] = score.events;
  assert.equal(row.trackId, 'media-track');
  assert.ok(row.reader && row.readerEntry);
  assert.ok(score.startup.csdText.includes('blueSharedReader ifileStart, iwrap'));
  const [target, start, duration, pathCount, ...fields] = row.pfields;
  assert.ok(score.startup.csdText.includes(';@blue-shared-prepared-readers ' + target));
  assert.equal(Buffer.from(fields.slice(8, 8 + pathCount)).toString('utf8'), path);
  const { startBeat, endBeat, bounded, tailSeconds, tempo } = score;
  return {
    startBeat,
    endBeat,
    bounded,
    tailSeconds,
    tempo: tempo.map((point) => ({ ...point, linear: false })),
    event: {
      startBeat: row.startBeat,
      endBeat: row.endBeat,
      // The prepared Rust profile has no authored arrangement, so it owns
      // target 1 independently of Electron's render-local instrument number.
      pfields: [1, start, duration, 0, ...fields.slice(0, 8), ...fields.slice(8 + pathCount)],
      sourceOrder: row.sourceOrder,
      renderedStart: row.readerEntry.renderedStart,
      renderedEnd: row.readerEntry.renderedEnd,
      entryFrame: row.readerEntry.entryFrame,
    },
    gates:
      score.startup.mixerGateBindings?.gates.map((gate) => [
        gate.locator.association,
        gate.initial,
      ]) ?? [],
  };
}
