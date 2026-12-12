import type { BlueData } from '../blue-data';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import type { CopyMode } from '../deep-copyable';
import type { TrackItem } from '../score/track/track';
import { generateUuid } from '../utilities/uuid';
import { assertClipItem, cloneTrackItem } from './clip-copy';

/** Arrangement behavior of a clip over a chosen scene span. */
export type ClipMode = 'oneShot' | 'loop';

/** Project-wide launcher grid. Fractions are divisions of a whole note. */
export const CLIP_LAUNCH_QUANTIZATIONS = ['1 bar', '1/2', '1/4', '1/8', '1/16', 'None'] as const;
/** Musical interval used to launch a clip or scene on the running performance clock. */
export type ClipLaunchQuantization = (typeof CLIP_LAUNCH_QUANTIZATIONS)[number];

/** Returns whether a serialized value names a supported launcher grid. */
export function isClipLaunchQuantization(value: unknown): value is ClipLaunchQuantization {
  return CLIP_LAUNCH_QUANTIZATIONS.some((setting) => setting === value);
}

/** Supported references for a newly launched clip's play position. */
export const CLIP_LAUNCH_MODES = [
  'triggerFromStart',
  'legatoFromClip',
  'legatoFromProject',
] as const;
/** Start at zero, inherit the playing Track clip’s local beat, or follow the Clips transport. */
export type ClipLaunchMode = (typeof CLIP_LAUNCH_MODES)[number];

/** Returns whether a serialized value names a supported clip launch mode. */
export function isClipLaunchMode(value: unknown): value is ClipLaunchMode {
  return CLIP_LAUNCH_MODES.some((mode) => mode === value);
}

/** Persistent address of a root Track in its owning group. */
export interface ClipTrackAddress {
  /** Stable ID of the root Track group. */
  groupId: string;
  /** Stable ID of the Track within its group. */
  trackId: string;
}

/** A sparse authored cell. Absence represents Keep Playing. */
export type SceneCell =
  | (ClipTrackAddress & {
      /** Explicit Stop with no Track material. */
      kind: 'stop';
    })
  | (ClipTrackAddress & {
      /** Occupied cell. */ kind: 'clip';
      /** Stable project-wide clip identity. */ id: string;
      /** Placement repetition policy. */ mode: ClipMode;
      /** Owned Track item at local beat zero. */ item: TrackItem;
    });

/** One independently ordered, persistent scene; empty scenes remain meaningful. */
export interface ClipScene {
  /** Stable scene identity. */ id: string;
  /** Nonblank display name; names need not be unique. */ name: string;
  /** Six-digit RGB color with a leading hash. */ color: string;
  /** Authored cells, at most one per group and Track pair. */ cells: SceneCell[];
}

/** Generates a new project clip ID during an explicit authoring operation. */
export function createClipId(): string {
  return generateUuid();
}

// History may fork an owner without cloning the whole project. Keep the
// validating project outside the authored graph and rebind it on installation.
const owners = new WeakMap<Clips, BlueData>();

export function bindClipsOwner(clips: Clips, data: BlueData, replace = true): Clips {
  if (replace || !owners.has(clips)) owners.set(clips, data);
  return clips;
}

export function assertOwnedClip(data: BlueData, cell: SceneCell): void {
  if (cell.kind !== 'clip') return;
  assertClipItem(data, cell.item);
  if (cell.item.getStartTime().toBeats(data.getScore().getTimeContext()) !== 0) {
    throw new Error('The outer clip start must be zero.');
  }
}

/** Ordered, dormant scene material owned by one project. */
export class Clips {
  /** Launch grid for this project. Older projects and new projects default to the next bar. */
  launchQuantization: ClipLaunchQuantization = '1 bar';
  /** Starting position for future launches, independently of the grid. Defaults to local beat zero. */
  launchMode: ClipLaunchMode = 'triggerFromStart';
  /** Authored scene order, independent of Score Track order. */
  readonly scenes: ClipScene[] = [];

  /** Finds a scene by its case-sensitive ID. */
  getScene(id: string): ClipScene | undefined {
    return this.scenes.find((scene) => scene.id === id);
  }

  private requireScene(id: string): ClipScene {
    const scene = this.getScene(id);
    if (!scene) throw new Error('Scene does not exist: ' + id);
    return scene;
  }

  /** Appends a fresh empty scene using the first free numbered default name. */
  addScene(): ClipScene {
    const names = new Set(this.scenes.map((scene) => scene.name));
    let n = 1;
    while (names.has('Scene ' + n)) n++;
    const scene: ClipScene = {
      id: generateUuid(),
      name: 'Scene ' + n,
      color: '#404040',
      cells: [],
    };
    this.scenes.push(scene);
    return scene;
  }

  /** Inserts an independent scene after its source with new scene and clip identities. */
  duplicateScene(id: string): ClipScene {
    const scene = this.requireScene(id);
    const duplicate: ClipScene = {
      id: generateUuid(),
      name: scene.name + ' copy',
      color: scene.color,
      cells: scene.cells.map((cell) =>
        cell.kind === 'stop'
          ? { ...cell }
          : { ...cell, id: createClipId(), item: cloneTrackItem(cell.item, 'duplication') },
      ),
    };
    this.scenes.splice(this.scenes.indexOf(scene) + 1, 0, duplicate);
    return duplicate;
  }

  /** Changes a nonblank scene name, returning whether it changed. */
  renameScene(id: string, name: string): boolean {
    if (!name.trim()) throw new Error('Scene names must not be blank.');
    const scene = this.requireScene(id);
    if (scene.name === name) return false;
    scene.name = name;
    return true;
  }

  /** Changes a scene RGB color, normalizing hex digits to lowercase. */
  setSceneColor(id: string, color: string): boolean {
    if (!/^#[0-9a-f]{6}$/i.test(color)) throw new Error('Expected a six-digit RGB scene color.');
    const scene = this.requireScene(id);
    const next = color.toLowerCase();
    if (scene.color === next) return false;
    scene.color = next;
    return true;
  }

  /** Moves a scene before the named sibling, or to the end for a null destination. */
  moveScene(id: string, beforeSceneId: string | null): boolean {
    const scene = this.requireScene(id);
    const from = this.scenes.indexOf(scene);
    const before =
      beforeSceneId === null
        ? this.scenes.length
        : this.scenes.indexOf(this.requireScene(beforeSceneId));
    if (before === from || before === from + 1) return false;
    this.scenes.splice(from, 1);
    this.scenes.splice(before > from ? before - 1 : before, 0, scene);
    return true;
  }

  /** Removes one scene and all of its cells. */
  removeScene(id: string): boolean {
    const scene = this.requireScene(id);
    this.scenes.splice(this.scenes.indexOf(scene), 1);
    return true;
  }

  /** Finds authored Track material, or undefined for Keep Playing. */
  getCell(id: string, groupId: string, trackId: string): SceneCell | undefined {
    return this.getScene(id)?.cells.find(
      (cell) => cell.groupId === groupId && cell.trackId === trackId,
    );
  }

  /**
   * Installs an owned cell at its Track address, replacing the previous cell atomically.
   *
   * @throws If the cell is invalid or its owning project cannot resolve its group and Track
   * IDs unambiguously.
   */
  setCell(id: string, cell: SceneCell): boolean {
    const scene = this.requireScene(id);
    if (!cell.groupId.trim() || !cell.trackId.trim())
      throw new Error('A cell needs a group and Track ID.');
    if (cell.kind !== 'stop' && cell.kind !== 'clip')
      throw new Error('Unsupported Clips cell kind.');
    const owner = owners.get(this);
    if (owner) {
      let matches = 0;
      let matchedGroup = false;
      for (const group of owner.getScore()) {
        if (group instanceof TrackLayerGroup && group.getUniqueId() === cell.groupId) {
          if (matchedGroup) throw new Error(`Ambiguous root Track group ID '${cell.groupId}'.`);
          matchedGroup = true;
          for (const track of group) if (track.getUniqueId() === cell.trackId) matches++;
        }
      }
      if (matches !== 1) throw new Error('Missing or ambiguous Clips Track address.');
      assertOwnedClip(owner, cell);
    }
    const previous = this.getCell(id, cell.groupId, cell.trackId);
    if (previous === cell || (cell.kind === 'stop' && previous?.kind === 'stop')) return false;
    if (cell.kind === 'clip') {
      if (!cell.id.trim() || (cell.mode !== 'oneShot' && cell.mode !== 'loop'))
        throw new Error('Invalid clip ID or mode.');
      if (
        this.scenes.some((row) =>
          row.cells.some(
            (entry) => entry !== previous && entry.kind === 'clip' && entry.id === cell.id,
          ),
        )
      )
        throw new Error('Duplicate clip ID.');
    }
    if (previous) scene.cells.splice(scene.cells.indexOf(previous), 1, cell);
    else scene.cells.push(cell);
    return true;
  }

  /** Removes one authored cell and keeps the row. */
  clearCell(id: string, groupId: string, trackId: string): boolean {
    const scene = this.requireScene(id),
      cell = this.getCell(id, groupId, trackId);
    if (!cell) return false;
    scene.cells.splice(scene.cells.indexOf(cell), 1);
    return true;
  }

  /** Clears all cells addressing the supplied Tracks, or the entire group when omitted. */
  removeTrackCells(groupId: string, trackIds?: ReadonlySet<string>): boolean {
    let changed = false;
    for (const scene of this.scenes) {
      const remaining = scene.cells.filter(
        (cell) => cell.groupId !== groupId || (trackIds && !trackIds.has(cell.trackId)),
      );
      if (remaining.length !== scene.cells.length) {
        scene.cells = remaining;
        changed = true;
      }
    }
    return changed;
  }

  /** Copies all authored identities and content, retaining reference targets until project remapping. */
  deepCopy(mode: CopyMode = 'history'): Clips {
    const copy = new Clips();
    copy.launchQuantization = this.launchQuantization;
    copy.launchMode = this.launchMode;
    for (const scene of this.scenes)
      copy.scenes.push({
        ...scene,
        cells: scene.cells.map((cell) =>
          cell.kind === 'stop' ? { ...cell } : { ...cell, item: cloneTrackItem(cell.item, mode) },
        ),
      });
    return copy;
  }
}
