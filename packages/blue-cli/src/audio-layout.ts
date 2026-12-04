import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  AudioClip,
  TrackLayerGroup,
  createAudioLayoutManifest,
  parseAudioFileMetadata,
  type AudioFileLayoutObservation,
  type BlueData,
} from '@blue/data';

/** Prepare playback paths and inspect source headers when mixer panning is enabled. */
export function prepareCliAudioLayout(project: BlueData, projectDirectory: string) {
  const panningEnabled = project.getMixer().isPanningEnabled();
  const windows = process.platform === 'win32';
  const observations = new Map<string, AudioFileLayoutObservation>();
  const playbackPaths = new Map<string, string>();
  for (const group of project.getScore()) {
    if (!(group instanceof TrackLayerGroup)) continue;
    for (const track of group) {
      for (const item of track) {
        if (!(item instanceof AudioClip)) continue;
        const filename = item.getAudioFile();
        if (observations.has(filename) || playbackPaths.has(filename)) continue;
        const isFileUrl = /^file:/i.test(filename);
        let source = filename;
        if (isFileUrl) {
          try {
            source = fileURLToPath(filename);
            if (source.includes('\0'))
              throw new Error('Decoded filename contains a null character');
          } catch (error) {
            throw new Error('Cannot resolve audio file URL ' + filename + ': ' + String(error));
          }
        } else if (panningEnabled) {
          const local = path.resolve(projectDirectory, filename);
          source = fs.existsSync(local) ? local : path.resolve(filename);
        }
        // Csound must play the same file whose header supplied the verified layout.
        if (panningEnabled || isFileUrl || windows) {
          playbackPaths.set(filename, windows ? source.replaceAll('\\', '/') : source);
        }
        if (!panningEnabled) continue;
        let metadata;
        try {
          const file = fs.openSync(source, 'r');
          try {
            const header = Buffer.alloc(Math.min(fs.fstatSync(file).size, 65536));
            fs.readSync(file, header, 0, header.length, 0);
            metadata = parseAudioFileMetadata(header);
          } finally {
            fs.closeSync(file);
          }
        } catch (error) {
          throw new Error('Cannot inspect audio file ' + filename + ': ' + String(error));
        }
        if (metadata.channels !== 1 && metadata.channels !== 2) {
          throw new Error(
            'Unsupported audio channel count for ' + filename + ': ' + metadata.channels,
          );
        }
        observations.set(filename, {
          filePath: filename,
          channels: metadata.channels,
          status: 'verified',
          sampleRate: metadata.sampleRate,
          duration: metadata.durationSeconds,
        });
      }
    }
  }
  if (!panningEnabled && playbackPaths.size === 0) return undefined;
  const manifest = createAudioLayoutManifest(observations);
  return playbackPaths.size === 0 ? manifest : { ...manifest, playbackPaths };
}
