import { createPortal } from 'react-dom';
import { Check, CircleAlert, Info, LoaderCircle, Settings, X } from 'lucide-react';
import React, { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react';
import type {
  InstrumentPatch,
  MachineEditorPatch,
  OrchestraPatch,
  ScoreObjectEditorTargetSnapshot,
} from '../../../../../../shared/project-editor';
import type { ProjectDocumentCommitMetadata } from '../../../../../../shared/project-history';
import { ConfirmationDialog } from '../../../../dialogs/ConfirmationDialog';
import { useBatchedTextEditor } from '../../../../../hooks/use-batched-text-editor';
import { useHostDocument } from '../../../../../hooks/use-host-document';
import { portalEventIsolationProps } from '../../../../../hooks/host-portals';
import { AppSelect } from '../../../../AppSelect';
import { cn } from '../../../../../lib/cn';
import { usePlaybackStore } from '../../../../../stores/playback-store';
import { useProjectStore, getProjectDocumentRevision } from '../../../../../stores/project-store';
import { executeProjectCommand } from '../../../../../lib/history-scope-router';
import { createProjectAudioAttempt } from '../../../../../hooks/use-shared-playback';
import SelectedCodeEditor from '../../editors/SelectedCodeEditor';
import { createBsbReplacementKeys } from '../../orchestra/bsb/bsb-completions';
import BSBCodeEditor from '../../orchestra/bsb/BSBCodeEditor';
import BSBUDOPanel from '../../orchestra/bsb/BSBUDOPanel';
import type { ScoreObjectEditorComponentProps } from '../editor-registry';
import ScoreObjectErrorDialog from './ScoreObjectErrorDialog';
import GeneratedScoreModal from './GeneratedScoreModal';
import JavaScriptRuntimeStatusIndicator from './JavaScriptRuntimeStatusIndicator';
import JythonRuntimeStatusIndicator from './JythonRuntimeStatusIndicator';
import { MachineAutomationEnvelope, MachineInterface } from './MachineAutomationControls';
import { useScoreObjectTest } from './useScoreObjectTest';

type MachineTab = 'interface' | 'score' | 'instrument' | 'automation' | 'udo' | 'comments';
const TABS: Array<{ id: MachineTab; label: string }> = [
  { id: 'interface', label: 'Interface' },
  { id: 'score', label: 'Score' },
  { id: 'instrument', label: 'Instrument' },
  { id: 'automation', label: 'Automation' },
  { id: 'udo', label: 'UDO' },
  { id: 'comments', label: 'Comments' },
];
const OUTPUT_OPTIONS = [
  {
    value: 'AUDIO',
    label: 'Audio',
    description: 'Plays this Machine’s instrument for the clip length.',
  },
  {
    value: 'SCORE',
    label: 'Score',
    description: 'Generates score events that can play other instruments.',
  },
  {
    value: 'BOTH',
    label: 'Both',
    description:
      'Generates score events that can play this Machine’s instrument and other instruments.',
  },
] as const;

const LANGUAGE_MODES = {
  PYTHON: 'python',
  JAVASCRIPT: 'javascript',
  CLOJURE: 'clojure',
  EXTERNAL: 'text',
} as const;
const MACHINE_APPLY_COMPATIBILITY =
  'Start Project Audio with a compatible Blue Engine to apply instrument changes.';

const HISTORY_LABELS: Record<MachineEditorPatch['type'], string> = {
  setOutputMode: 'Change Machine output',
  setScoreSource: 'Change Machine score source',
  setScoreText: 'Edit Machine score',
  setInstrument: 'Edit Machine instrument',
  setComment: 'Edit Machine comment',
  setEditEnabled: 'Change Machine code editing',
  bsbInterface: 'Edit Machine interface',
  setAutomation: 'Edit Machine automation',
};

export default function MachineEditor(props: ScoreObjectEditorComponentProps): React.ReactElement {
  if (props.document.editor.kind !== 'machine') return <></>;
  return <MachineEditorContent {...props} editor={props.document.editor} />;
}

function applyProblem(reason?: string, recovery?: string, restart = false): string {
  const detail = reason?.trim();
  // A restart instruction is already a complete recovery action, including
  // in the direct IPC reply that can arrive before the canonical status.
  if (detail && /(?:reopen|restart) project audio/i.test(detail)) return detail;
  const action =
    recovery ??
    (restart
      ? 'Restart Project Audio to apply the instrument.'
      : 'Correct the instrument and apply again.');
  return detail && !detail.includes(action) ? [detail, action].join(' ') : detail || action;
}

function MachineAudioApply({
  target,
  documentId,
  sessionId,
  hostDocument,
}: {
  target: ScoreObjectEditorTargetSnapshot;
  documentId: string;
  sessionId: number;
  hostDocument: Document | null;
}): React.ReactElement {
  const currentAudio = (state: ReturnType<typeof usePlaybackStore.getState>) => {
    const shared = state.sharedPlaybackStatus;
    return shared?.fence?.documentId === documentId && shared.fence.sessionId === sessionId
      ? shared
      : null;
  };
  const audio = usePlaybackStore(currentAudio);
  const application = audio?.machineApplications?.[target.selectionId];
  const incompatible = audio?.readiness === 'ready' && !audio.machineApplications;
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<{
    generation: string | undefined;
    revision: number;
    failure?: string;
  } | null>(null);
  const active = useRef(false);
  const inFlight = useRef(false);
  useEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);
  const waiting = busy || application?.state === 'preparing';
  const currentFeedback =
    feedback &&
    feedback.generation === audio?.fence?.generation &&
    (audio?.fence?.documentRevision ?? 0) <= feedback.revision
      ? feedback
      : null;
  const [dismissed, setDismissed] = useState<string>();
  const problem = incompatible
    ? MACHINE_APPLY_COMPATIBILITY
    : waiting
      ? undefined
      : (currentFeedback?.failure ??
        (application?.state === 'failed' || application?.state === 'restart-required'
          ? applyProblem(
              application.reason,
              application.recovery,
              application.state === 'restart-required',
            )
          : undefined));
  const statusText = problem
    ? undefined
    : waiting
      ? 'Applying instrument'
      : application?.state === 'pending'
        ? 'Instrument changes pending'
        : application?.state === 'applied' || currentFeedback
          ? 'Instrument applied'
          : undefined;
  const expanded = !!problem && problem !== dismissed;
  const statusId = useId();
  useEffect(() => {
    setDismissed(undefined);
  }, [problem]);

  const apply = async () => {
    const request = window.blueAPI?.applyMachineToAudio;
    if (!request || inFlight.current || waiting || incompatible) return;
    inFlight.current = true;
    setBusy(true);
    setFeedback(null);
    const generation = currentAudio(usePlaybackStore.getState())?.fence?.generation;
    let revision = getProjectDocumentRevision();
    const hostWindow = hostDocument?.defaultView;
    const isCurrent = () => {
      const project = useProjectStore.getState();
      return (
        active.current &&
        !hostWindow?.closed &&
        project.documentId === documentId &&
        project.sessionId === sessionId
      );
    };
    const stillOwnsApply = () =>
      isCurrent() && currentAudio(usePlaybackStore.getState())?.fence?.generation === generation;
    try {
      await executeProjectCommand(async () => {
        if (!stillOwnsApply()) return;
        await useProjectStore.getState().flushPendingPatches();
        if (!stillOwnsApply()) return;
        revision = getProjectDocumentRevision();
        const result = await request({
          ...createProjectAudioAttempt({ documentId, sessionId }),
          target,
          expectedSourceRevision: revision,
        });
        if (!stillOwnsApply()) return;
        if (result.disposition === 'accepted') {
          setFeedback({ generation, revision });
          void window.blueAPI.getSharedPlaybackStatus?.().then(
            (status) => {
              if (stillOwnsApply()) usePlaybackStore.getState().acceptSharedPlaybackStatus(status);
            },
            () => {},
          );
        } else if (result.disposition !== 'superseded' && result.disposition !== 'cancelled') {
          setFeedback({
            generation,
            revision,
            failure:
              result.disposition === 'unavailable'
                ? (result.recovery ?? MACHINE_APPLY_COMPATIBILITY)
                : applyProblem(result.reason, result.recovery),
          });
        }
      }, hostDocument ?? undefined);
    } catch (error) {
      if (stillOwnsApply()) {
        setFeedback({
          generation,
          revision,
          failure: error instanceof Error ? error.message : String(error),
        });
      }
    } finally {
      inFlight.current = false;
      if (isCurrent()) setBusy(false);
    }
  };

  return (
    <>
      <div className="flex shrink-0 items-center gap-1">
        {problem && !expanded && (
          <button
            type="button"
            aria-label="Show audio message"
            title={problem}
            className="rounded p-1 text-app-warning hover:bg-app-hover"
            onClick={() => setDismissed(undefined)}
          >
            <CircleAlert className="size-4" aria-hidden="true" />
          </button>
        )}
        <button
          type="button"
          className="inline-flex items-center gap-1.5 whitespace-nowrap rounded border border-app-border bg-app-surface px-2 py-0.5 text-role-body hover:bg-app-hover disabled:opacity-50"
          disabled={waiting || incompatible}
          title={!problem ? statusText : undefined}
          aria-describedby={expanded || (!problem && statusText) ? statusId : undefined}
          onClick={() => void apply()}
        >
          {!problem &&
            (waiting ? (
              <LoaderCircle className="size-3 animate-spin" aria-hidden="true" />
            ) : application?.state === 'pending' ? (
              <span className="size-1.5 rounded-full bg-app-accent" aria-hidden="true" />
            ) : (
              statusText && <Check className="size-3 text-app-success" aria-hidden="true" />
            ))}
          Apply to Audio
        </button>
        {!problem && statusText && (
          <span role="status" id={statusId} className="sr-only">
            {statusText}
          </span>
        )}
      </div>
      {expanded && (
        <div className="order-last flex min-w-0 basis-full items-start gap-2 border-t border-app-border py-1.5 text-role-body">
          <CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-app-warning" />
          <div
            role="status"
            id={statusId}
            className="max-h-20 min-w-0 flex-1 overflow-y-auto py-0.5 break-words whitespace-pre-wrap text-app-text"
          >
            {problem}
          </div>
          <button
            type="button"
            aria-label="Dismiss audio message"
            title="Dismiss audio message"
            className="shrink-0 rounded p-0.5 text-app-text-muted hover:bg-app-hover hover:text-app-text-strong"
            onClick={() => setDismissed(problem)}
          >
            <X aria-hidden="true" className="size-4" />
          </button>
        </div>
      )}
    </>
  );
}

function MachineEditorContent({
  document,
  editor,
  onPatch,
  projectUdos,
  librarySessionId,
  preparePreview,
}: ScoreObjectEditorComponentProps & {
  editor: Extract<ScoreObjectEditorComponentProps['document']['editor'], { kind: 'machine' }>;
}): React.ReactElement {
  const [selectedTab, setActiveTab] = useState<MachineTab>('interface');
  const [showScoreHelp, setShowScoreHelp] = useState(false);
  const [draftOutput, setDraftOutput] = useState<typeof editor.outputMode | null>(null);
  const hostDocument = useHostDocument();
  const outputId = useId();
  const projectDocumentId = useProjectStore((state) => state.documentId);
  const projectSessionId = useProjectStore((state) => state.sessionId);
  useEffect(() => {
    setDraftOutput(null);
  }, [document.target.selectionId, editor.outputMode, librarySessionId]);
  const visibleTabs = TABS.filter((tab) => {
    if (tab.id === 'score') return editor.hasCustomScore;
    if (['instrument', 'automation', 'udo'].includes(tab.id)) return editor.hasPrivateInstrument;
    return true;
  });
  const activeTab = visibleTabs.some((tab) => tab.id === selectedTab) ? selectedTab : 'interface';
  useEffect(() => {
    if (activeTab !== 'score') setShowScoreHelp(false);
  }, [activeTab]);
  const auditionOwner = useRef<object>({});
  const auditioning = usePlaybackStore(
    (state) => state.isAuditioning && state.auditionOwner === auditionOwner.current,
  );
  const preparingAudition = usePlaybackStore(
    (state) => state.localAuditionAttempt?.owner === auditionOwner.current,
  );
  const [auditionFailure, setAuditionFailure] = useState<string | null>(null);
  const audition = usePlaybackStore((state) => state.auditionScoreObjects);
  const stopAudition = usePlaybackStore((state) => state.stopAuditioning);
  const containerRef = useRef<HTMLDivElement>(null);
  const mountedRef = useRef(true);
  const { testing, testOutput, testError, runTest, clearTestOutput, clearTestError } =
    useScoreObjectTest(document.target, librarySessionId, preparePreview);
  useEffect(() => {
    mountedRef.current = true;
    setAuditionFailure(null);
    return () => {
      mountedRef.current = false;
      const playback = usePlaybackStore.getState();
      if (
        (playback.isAuditioning && playback.auditionOwner === auditionOwner.current) ||
        playback.localAuditionAttempt?.owner === auditionOwner.current
      ) {
        void playback.stopAuditioning(auditionOwner.current);
      }
      auditionOwner.current = {};
    };
  }, [librarySessionId, document.target.selectionId]);
  const patch = useCallback(
    (machine: MachineEditorPatch, metadata?: ProjectDocumentCommitMetadata) => {
      onPatch(
        { type: 'updateTypeSpecificEditor', target: document.target, patch: { machine } },
        { label: HISTORY_LABELS[machine.type], ...metadata },
      );
    },
    [document.target, onPatch],
  );
  useEffect(() => {
    const element = containerRef.current;
    const handleKey = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 't') {
        event.preventDefault();
        void runTest();
      }
    };
    element?.addEventListener('keydown', handleKey);
    return () => element?.removeEventListener('keydown', handleKey);
  }, [runTest]);

  const handleInstrumentPatch = useCallback(
    (value: InstrumentPatch, metadata?: ProjectDocumentCommitMetadata) => {
      if (value.bsbInterface) patch({ type: 'bsbInterface', patch: value.bsbInterface }, metadata);
      for (const field of [
        'instrumentText',
        'alwaysOnInstrumentText',
        'globalOrc',
        'globalSco',
      ] as const) {
        if (value[field] !== undefined) {
          patch({ type: 'setInstrument', field, value: value[field] }, metadata);
        }
      }
    },
    [patch],
  );
  const handleOrchestraPatch = useCallback((_value: OrchestraPatch) => {}, []);
  const scoreField = editor.scoreMode === 'SCRIPT' ? 'code' : 'noteText';
  const editorMode = editor.scoreMode === 'SCRIPT' ? LANGUAGE_MODES[editor.languageType] : 'sco';
  const objectNames = editor.bsbInstrument.objectNames;
  const scoreCompletionOptions = useMemo(
    () => ({
      bsbReplacementKeys: createBsbReplacementKeys(
        editor.outputMode === 'BOTH' ? [...new Set([...objectNames, 'MACHINE_ID'])] : objectNames,
      ),
    }),
    [objectNames, editor.outputMode],
  );
  const bsbInstrument = useMemo(
    () => ({
      ...editor.bsbInstrument,
      automationParameters: editor.automationParameters,
    }),
    [editor.bsbInstrument, editor.automationParameters],
  );
  const updateInterface = useCallback<
    React.ComponentProps<typeof MachineInterface>['onBsbInterfacePatch']
  >(
    (value, metadata, automationPhase) =>
      patch({ type: 'bsbInterface', patch: value, automationPhase }, metadata),
    [patch],
  );

  const editCodeControl = (
    <label className="flex items-center gap-1 text-role-body">
      <input
        type="checkbox"
        checked={editor.editEnabled}
        onChange={(event) => patch({ type: 'setEditEnabled', value: event.target.checked })}
      />
      Edit code
    </label>
  );

  return (
    <div
      ref={containerRef}
      className="flex h-full min-h-0 flex-col bg-app-bg text-app-text"
      tabIndex={-1}
    >
      <div className="flex shrink-0 flex-wrap items-center gap-x-2 border-b border-app-border bg-app-surface-strong px-2">
        <div className="mr-auto flex flex-wrap items-end gap-1">
          {visibleTabs.map((tab) => (
            <button
              key={tab.id}
              type="button"
              className={cn(
                'border-b-2 px-3 py-2 text-role-body',
                activeTab === tab.id
                  ? 'border-app-accent text-app-text-strong'
                  : 'border-transparent text-app-text-muted hover:text-app-text-strong',
              )}
              onClick={() => setActiveTab(tab.id)}
            >
              {tab.label}
            </button>
          ))}
        </div>
        <div className="flex items-center gap-2 py-1">
          <button
            type="button"
            className="rounded border border-app-border bg-app-surface px-2 py-0.5 text-role-body aria-disabled:opacity-50"
            aria-disabled={testing}
            onClick={() => void runTest()}
            title="Generate and inspect score (Cmd/Ctrl+T)"
          >
            {testing ? 'Testing...' : 'Test'}
          </button>
          <button
            type="button"
            aria-label="Machine Configuration"
            aria-haspopup="dialog"
            aria-expanded={draftOutput !== null}
            title="Machine Configuration"
            className="flex items-center justify-center rounded border border-app-border bg-app-surface px-1.5 py-0.5 text-app-text-muted hover:bg-app-hover hover:text-app-text-strong focus-visible:outline focus-visible:outline-app-focus disabled:opacity-50"
            disabled={testing}
            onClick={() => setDraftOutput(editor.outputMode)}
          >
            <Settings className="size-4" aria-hidden="true" />
          </button>
        </div>
        {!librarySessionId &&
          editor.hasPrivateInstrument &&
          projectDocumentId &&
          window.blueAPI?.applyMachineToAudio && (
            <MachineAudioApply
              key={JSON.stringify([
                projectDocumentId,
                projectSessionId,
                document.target.selectionId,
                document.target.ownerKind,
              ])}
              target={document.target}
              documentId={projectDocumentId}
              sessionId={projectSessionId}
              hostDocument={hostDocument}
            />
          )}
        {librarySessionId && (
          <button
            type="button"
            className="rounded border border-app-border bg-app-surface px-2 py-0.5 text-role-body"
            onClick={() => {
              const owner = auditionOwner.current;
              if (auditioning || preparingAudition) void stopAudition(owner);
              else
                void (async () => {
                  setAuditionFailure(null);
                  await preparePreview?.();
                  if (mountedRef.current && auditionOwner.current === owner) {
                    await audition({ librarySessionId }, owner);
                  }
                })().catch((error: unknown) => {
                  if (mountedRef.current && auditionOwner.current === owner) {
                    setAuditionFailure(error instanceof Error ? error.message : String(error));
                  }
                });
            }}
          >
            {preparingAudition ? 'Cancel audition' : auditioning ? 'Stop audition' : 'Audition'}
          </button>
        )}
        {auditionFailure && (
          <span
            role="status"
            className="max-h-20 min-w-0 basis-full overflow-y-auto border-t border-app-border py-1.5 text-role-body break-words text-app-text"
          >
            {auditionFailure}
          </span>
        )}
      </div>
      <ScoreObjectErrorDialog error={testError} onClose={clearTestError} />
      <div className="min-h-0 flex-1 overflow-hidden">
        {activeTab === 'interface' && (
          <MachineInterface
            key={document.target.selectionId}
            document={document}
            librarySessionId={librarySessionId}
            instrument={bsbInstrument}
            onBsbInterfacePatch={updateInterface}
          />
        )}
        {activeTab === 'score' && (
          <div className="flex h-full flex-col">
            <div className="flex shrink-0 flex-wrap items-center gap-2 border-b border-app-border px-3 py-1 text-role-body">
              <label className="flex items-center gap-1">
                Score source
                <AppSelect
                  aria-label="Machine score source"
                  value={editor.scoreMode}
                  onValueChange={(value) =>
                    patch({ type: 'setScoreSource', scoreMode: value as typeof editor.scoreMode })
                  }
                  options={[
                    { value: 'CSOUND_SCORE', label: 'Note text' },
                    { value: 'SCRIPT', label: 'Script' },
                  ]}
                />
              </label>
              <button
                type="button"
                aria-label="Machine score help"
                title="Score help"
                aria-haspopup="dialog"
                className="rounded p-1 text-app-text-muted hover:bg-app-hover hover:text-app-text focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-app-focus"
                onClick={() => setShowScoreHelp(true)}
              >
                <Info className="h-4 w-4" />
              </button>
              {editor.scoreMode === 'SCRIPT' && (
                <>
                  <label className="flex items-center gap-1">
                    Language
                    <AppSelect
                      aria-label="Machine script language"
                      value={editor.languageType}
                      onValueChange={(value) =>
                        patch({
                          type: 'setScoreSource',
                          scoreMode: editor.scoreMode,
                          languageType: value as typeof editor.languageType,
                        })
                      }
                      options={[
                        { value: 'PYTHON', label: 'Python' },
                        { value: 'JAVASCRIPT', label: 'JavaScript' },
                        { value: 'CLOJURE', label: 'Clojure' },
                        { value: 'EXTERNAL', label: 'External' },
                      ]}
                    />
                  </label>
                  {editor.languageType === 'EXTERNAL' && (
                    <MachineTextField
                      key={`${document.target.selectionId}:commandLine`}
                      field="commandLine"
                      selectionId={document.target.selectionId}
                      value={editor.commandLine}
                      readOnly={!editor.editEnabled}
                      onChange={(value, metadata) =>
                        patch({ type: 'setScoreText', field: 'commandLine', value }, metadata)
                      }
                    />
                  )}
                  {editor.languageType === 'PYTHON' && editor.hasCustomScore && (
                    <JythonRuntimeStatusIndicator />
                  )}
                  {editor.languageType === 'JAVASCRIPT' && editor.hasCustomScore && (
                    <JavaScriptRuntimeStatusIndicator />
                  )}
                </>
              )}
              {editCodeControl}
            </div>
            <div className="min-h-0 flex-1">
              <SelectedCodeEditor
                value={editor[scoreField]}
                mode={editorMode}
                active={true}
                readOnly={!editor.editEnabled}
                ariaLabel={`Machine ${scoreField} editor`}
                javaBlueCompletionOptions={scoreCompletionOptions}
                typingGroupingMs={500}
                historyMetadata={{
                  fieldId: `score-object:${document.target.selectionId}:${scoreField}`,
                  gestureId: `project-text:score-object:${document.target.selectionId}:${scoreField}`,
                  label: 'Edit Machine score',
                  phase: 'update',
                }}
                onChange={(value, metadata) =>
                  patch({ type: 'setScoreText', field: scoreField, value }, metadata)
                }
              />
            </div>
          </div>
        )}
        {activeTab === 'instrument' && (
          <div className="flex h-full flex-col">
            <div className="min-h-0 flex-1">
              <BSBCodeEditor
                toolbarEnd={editCodeControl}
                instrument={bsbInstrument}
                projectUdos={projectUdos}
                readOnly={!editor.editEnabled}
                onInstrumentPatch={handleInstrumentPatch}
                onOrchestraPatch={handleOrchestraPatch}
              />
            </div>
          </div>
        )}
        {activeTab === 'automation' && (
          <div className="flex h-full flex-col">
            <div className="min-h-0 flex-1">
              <MachineAutomationEnvelope
                document={document}
                librarySessionId={librarySessionId}
                parameters={editor.automationParameters}
                onAutomationPatch={(parameterId, updates, metadata) =>
                  patch({ type: 'setAutomation', parameterId, ...updates }, metadata)
                }
              />
            </div>
          </div>
        )}
        {activeTab === 'udo' && (
          <div className="h-full overflow-auto" tabIndex={0} aria-label="Machine UDO workspace">
            <div className="h-full min-h-96">
              <BSBUDOPanel
                toolbarEnd={editCodeControl}
                readOnly={!editor.editEnabled}
                instrument={bsbInstrument}
                projectUdos={projectUdos}
                onInstrumentPatch={handleInstrumentPatch}
              />
            </div>
          </div>
        )}
        {activeTab === 'comments' && (
          <MachineTextField
            key={`${document.target.selectionId}:comment`}
            field="comment"
            selectionId={document.target.selectionId}
            value={editor.comment}
            onChange={(value, metadata) => patch({ type: 'setComment', value }, metadata)}
          />
        )}
      </div>
      {draftOutput !== null &&
        hostDocument &&
        createPortal(
          <div {...portalEventIsolationProps}>
            <ConfirmationDialog
              open
              title="Machine Configuration"
              className="max-h-[calc(100dvh-2rem)] overflow-y-auto"
              actions={[
                { id: 'cancel', label: 'Cancel', intent: 'cancel' },
                {
                  id: 'apply',
                  label: 'Apply',
                  intent: 'primary',
                  disabled: draftOutput === editor.outputMode,
                },
              ]}
              cancelActionId="cancel"
              initialFocusActionId="cancel"
              onDecision={(action) => {
                setDraftOutput(null);
                if (action === 'apply') {
                  patch({ type: 'setOutputMode', outputMode: draftOutput });
                }
              }}
            >
              <fieldset className="text-role-body">
                <legend>Machine output</legend>
                <div className="mt-2 flex divide-x divide-app-border overflow-hidden rounded border border-app-border">
                  {OUTPUT_OPTIONS.map(({ value, label, description }) => (
                    <label key={value} className="flex-1 text-center" title={description}>
                      <input
                        type="radio"
                        name={outputId}
                        className="peer sr-only"
                        aria-label={label}
                        aria-describedby={`${outputId}-${value}`}
                        checked={draftOutput === value}
                        onChange={() => setDraftOutput(value)}
                      />
                      <span className="block cursor-pointer px-2 py-1 text-app-text-muted hover:bg-app-hover peer-checked:bg-app-selection peer-checked:text-app-text-strong peer-focus-visible:outline peer-focus-visible:-outline-offset-2 peer-focus-visible:outline-app-focus">
                        {label}
                      </span>
                    </label>
                  ))}
                </div>
                {OUTPUT_OPTIONS.map(({ value, description }) => (
                  <p
                    key={value}
                    id={`${outputId}-${value}`}
                    hidden={draftOutput !== value}
                    className="mt-2"
                  >
                    {description}
                  </p>
                ))}
              </fieldset>
            </ConfirmationDialog>
          </div>,
          hostDocument.body,
        )}
      {showScoreHelp &&
        hostDocument &&
        createPortal(
          <div {...portalEventIsolationProps}>
            <ConfirmationDialog
              open
              title="Machine score help"
              actions={[{ id: 'close', label: 'Close', intent: 'cancel' }]}
              cancelActionId="close"
              onDecision={() => setShowScoreHelp(false)}
            >
              <div className="space-y-3 text-role-body">
                <p>
                  Use ordinary numeric or named targets to play other instruments, for example{' '}
                  <code>i7 0 1</code> or <code>i"Lead" 0 1</code>.
                </p>
                {editor.hasPrivateInstrument ? (
                  <p>
                    In Both output, use <code>&lt;MACHINE_ID&gt;</code> to play this Machine's
                    instrument, for example <code>i&lt;MACHINE_ID&gt; 0 1</code>. Self and ordinary
                    targets can be mixed in the same passage. Both adds no automatic note.
                  </p>
                ) : (
                  <p>
                    Score output plays other instruments. Switch to Both to also play this Machine's
                    embedded instrument from the generated score.
                  </p>
                )}
              </div>
            </ConfirmationDialog>
          </div>,
          hostDocument.body,
        )}
      {testOutput !== null && <GeneratedScoreModal text={testOutput} onClose={clearTestOutput} />}
    </div>
  );
}

function MachineTextField({
  field,
  selectionId,
  value,
  readOnly,
  onChange,
}: {
  field: 'comment' | 'commandLine';
  selectionId: string;
  value: string;
  readOnly?: boolean;
  onChange: (value: string, metadata?: ProjectDocumentCommitMetadata) => void;
}): React.ReactElement {
  const isComment = field === 'comment';
  const editor = useBatchedTextEditor({
    value,
    onChange,
    fieldId: `score-object:${selectionId}:${field}`,
    label: isComment ? 'Edit Machine comment' : 'Edit Machine command line',
    debounceMs: 500,
    splitOnWhitespace: false,
    hostDocument: useHostDocument(),
  });
  const controlProps = {
    value: editor.text,
    readOnly,
    'data-history-scope': 'project',
    onChange: (event: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => {
      const input = event.nativeEvent as InputEvent;
      const { value, selectionStart, selectionEnd } = event.currentTarget;
      editor.handleTextChange(value, {
        inputType: input.inputType,
        insertedText: input.data,
        isComposing: input.isComposing,
        selectionStart,
        selectionEnd,
      });
    },
    onSelect: (event: React.SyntheticEvent<HTMLInputElement | HTMLTextAreaElement>) =>
      editor.handleSelectionChange(
        event.currentTarget.selectionStart,
        event.currentTarget.selectionEnd,
      ),
    onCompositionStart: editor.handleCompositionStart,
    onCompositionEnd: editor.handleCompositionEnd,
    onBlur: editor.flush,
  };

  return isComment ? (
    <label className="flex h-full flex-col gap-1 p-3 text-role-body">
      Comment
      <textarea
        {...controlProps}
        aria-label="Machine comment"
        className="min-h-0 flex-1 resize-none rounded border border-app-border bg-app-canvas px-2 py-1"
      />
    </label>
  ) : (
    <label className="flex min-w-48 flex-1 items-center gap-1">
      Command line
      <input
        {...controlProps}
        aria-label="Machine command line"
        className="min-w-0 flex-1 rounded border border-app-border bg-app-surface px-1"
      />
    </label>
  );
}
