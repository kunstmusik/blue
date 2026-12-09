import { useId, useLayoutEffect, useRef, useState } from 'react';
import { AppSelect } from '../../../AppSelect';
import ColorPickerButton from '../../../ColorPicker';
import {
  clipsPatchActionLabel,
  type ClipCellSnapshot,
  type ClipSceneSnapshot,
  type ClipsPatch,
} from '../../../../../shared/project-editor';
import { ClipsDialog, clipField } from './ClipsDialog';
import { useHostDocument } from '../../../../hooks/use-host-document';
import {
  clipTrackRef,
  commitClipsPatch,
  type ClipColumn,
  type ClipsContext,
} from './clip-commands';

export default function ClipMetadataDialog({
  scene,
  clip,
  column,
  context,
  onClose,
}: {
  scene: ClipSceneSnapshot;
  clip?: Extract<ClipCellSnapshot, { kind: 'clip' }>;
  column?: ClipColumn;
  context: ClipsContext;
  onClose: () => void;
}) {
  const [initial] = useState(() => ({
    name: (clip ?? scene).name,
    color: (clip ?? scene).color,
    mode: clip?.mode,
  }));
  const [name, setName] = useState(initial.name);
  const [color, setColor] = useState(initial.color);
  const [mode, setMode] = useState(initial.mode ?? 'oneShot');
  const [error, setError] = useState('');
  const [pending, setPending] = useState(false);
  const submission = useRef<symbol | null>(null);
  const host = useHostDocument();
  useLayoutEffect(() => {
    const abandon = () => {
      submission.current = null;
    };
    const window = host?.defaultView;
    window?.addEventListener('pagehide', abandon);
    return () => {
      abandon();
      window?.removeEventListener('pagehide', abandon);
    };
  }, [host]);
  const nameId = useId();
  const nameErrorId = useId();
  const modeId = useId();
  const colorId = useId();
  const unchangedId = useId();
  const invalidName = name !== initial.name && !name.trim();
  const changed = {
    ...(name !== initial.name ? { name } : {}),
    ...(color !== initial.color ? { color } : {}),
    ...(clip && mode !== initial.mode ? { mode } : {}),
  };
  const unchanged = Object.keys(changed).length === 0;
  const current = clip ?? scene;
  const conflict =
    current.name !== initial.name || current.color !== initial.color || clip?.mode !== initial.mode;
  const conflictMessage =
    'This item changed while you were editing it. Reopen the editor to use its current values.';

  async function apply() {
    if (submission.current || conflict || unchanged || invalidName) return;
    const command: ClipsPatch =
      clip && column
        ? {
            type: 'updateClip',
            sceneId: scene.id,
            track: clipTrackRef(column, context),
            clipId: clip.clipId,
            ...changed,
          }
        : { type: 'updateScene', sceneId: scene.id, ...changed };
    const owner = Symbol();
    submission.current = owner;
    const ownsSubmission = () => submission.current === owner;
    setPending(true);
    setError('');
    try {
      await commitClipsPatch(
        context,
        command,
        clipsPatchActionLabel(command),
        undefined,
        ownsSubmission,
      );
      if (ownsSubmission()) onClose();
    } catch (cause) {
      if (ownsSubmission()) {
        submission.current = null;
        setPending(false);
        setError(cause instanceof Error ? cause.message : String(cause));
      }
    }
  }

  return (
    <ClipsDialog
      title={clip ? 'Edit clip' : 'Edit scene'}
      onClose={onClose}
      action="Apply"
      disabled={pending || conflict || unchanged || invalidName}
      actionDescriptionId={unchanged ? unchangedId : invalidName ? nameErrorId : undefined}
      error={!pending && conflict ? conflictMessage : error}
      onAccept={() => void apply()}
    >
      <fieldset className="min-w-0 space-y-3" disabled={pending}>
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
      </fieldset>
    </ClipsDialog>
  );
}
