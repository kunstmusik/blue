import { useState } from 'react';
import type {
  ClipCellSnapshot,
  ClipSceneSnapshot,
  ClipsPatch,
} from '../../../../../shared/project-editor';
import { ClipsDialog, clipField } from './ClipsDialog';
import { clipTrackRef, type ClipColumn, type ClipsContext } from './clip-commands';

export default function ClipMetadataDialog({
  scene,
  clip,
  column,
  context,
  onClose,
  onApply,
}: {
  scene: ClipSceneSnapshot;
  clip?: Extract<ClipCellSnapshot, { kind: 'clip' }>;
  column?: ClipColumn;
  context: ClipsContext;
  onClose: () => void;
  onApply: (command: ClipsPatch) => void;
}) {
  const initial = clip ?? scene;
  const [name, setName] = useState(initial.name);
  const [color, setColor] = useState(initial.color);
  const [mode, setMode] = useState(clip?.mode ?? 'oneShot');
  const changed = {
    ...(name !== initial.name ? { name } : {}),
    ...(color !== initial.color ? { color } : {}),
    ...(clip && mode !== clip.mode ? { mode } : {}),
  };
  return (
    <ClipsDialog
      title={clip ? 'Edit clip' : 'Edit scene'}
      onClose={onClose}
      action="Apply"
      disabled={Object.keys(changed).length === 0 || (name !== initial.name && !name.trim())}
      onAccept={() => {
        onApply(
          clip && column
            ? {
                type: 'updateClip',
                sceneId: scene.id,
                track: clipTrackRef(column, context),
                clipId: clip.clipId,
                ...changed,
              }
            : { type: 'updateScene', sceneId: scene.id, ...changed },
        );
      }}
    >
      <label className="block">
        Name
        <input className={clipField} value={name} onChange={(e) => setName(e.target.value)} />
      </label>
      <label className="flex items-center gap-3">
        Color
        <input type="color" value={color} onChange={(e) => setColor(e.target.value)} />
      </label>
      {clip && (
        <label className="block">
          Mode
          <select
            className={clipField}
            value={mode}
            onChange={(e) => setMode(e.target.value === 'loop' ? 'loop' : 'oneShot')}
          >
            <option value="oneShot">One-shot</option>
            <option value="loop">Loop</option>
          </select>
        </label>
      )}
    </ClipsDialog>
  );
}
