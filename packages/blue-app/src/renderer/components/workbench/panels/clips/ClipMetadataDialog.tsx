import { useId, useState } from 'react';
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
  const nameErrorId = useId();
  const unchangedId = useId();
  const invalidName = name !== initial.name && !name.trim();
  const changed = {
    ...(name !== initial.name ? { name } : {}),
    ...(color !== initial.color ? { color } : {}),
    ...(clip && mode !== clip.mode ? { mode } : {}),
  };
  const unchanged = Object.keys(changed).length === 0;
  return (
    <ClipsDialog
      title={clip ? 'Edit clip' : 'Edit scene'}
      onClose={onClose}
      action="Apply"
      disabled={unchanged || invalidName}
      actionDescriptionId={unchanged ? unchangedId : invalidName ? nameErrorId : undefined}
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
      <div>
        <label className="block">
          Name
          <input
            className={clipField}
            value={name}
            aria-invalid={invalidName || undefined}
            aria-describedby={invalidName ? nameErrorId : undefined}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        {invalidName && (
          <p id={nameErrorId} className="mt-1 text-role-callout text-app-danger">
            Name cannot be blank.
          </p>
        )}
      </div>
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
      <div id={unchangedId} role="status" className="text-role-callout text-app-text-muted">
        {unchanged ? 'There are no changes to apply.' : null}
      </div>
    </ClipsDialog>
  );
}
