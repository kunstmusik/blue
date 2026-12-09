import { useId, useState } from 'react';
import { AppSelect } from '../../../AppSelect';
import ColorPickerButton from '../../../ColorPicker';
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
  const nameId = useId();
  const nameErrorId = useId();
  const modeId = useId();
  const colorId = useId();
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
        <label htmlFor={nameId} className="block">
          Name
        </label>
        <input
          id={nameId}
          className={clipField}
          value={name}
          aria-invalid={invalidName || undefined}
          aria-describedby={invalidName ? nameErrorId : undefined}
          onChange={(e) => setName(e.target.value)}
        />
        {invalidName && (
          <p id={nameErrorId} className="mt-1 text-role-callout text-app-danger">
            Name cannot be blank.
          </p>
        )}
      </div>
      <div className="flex items-center gap-3">
        <label htmlFor={colorId}>Color</label>
        <ColorPickerButton id={colorId} ariaLabel="Color" value={color} onChange={setColor} />
      </div>
      {clip && (
        <div>
          <label htmlFor={modeId} className="block">
            Mode
          </label>
          <AppSelect
            id={modeId}
            className="w-full"
            value={mode}
            onValueChange={(value) => setMode(value === 'loop' ? 'loop' : 'oneShot')}
            options={[
              { value: 'oneShot', label: 'One-shot' },
              { value: 'loop', label: 'Loop' },
            ]}
          />
        </div>
      )}
      <div id={unchangedId} role="status" className="text-role-callout text-app-text-muted">
        {unchanged ? 'There are no changes to apply.' : null}
      </div>
    </ClipsDialog>
  );
}
