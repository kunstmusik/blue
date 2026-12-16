import { createPortal } from 'react-dom';
import { ConfirmationDialog } from '../../../../dialogs/ConfirmationDialog';
import { useHostDocument } from '../../../../../hooks/use-host-document';
import { portalEventIsolationProps } from '../../../../../hooks/host-portals';
import type { ProjectDocumentCommitMetadata } from '../../../../../../shared/project-history';
import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { clamp, parseJavaDecimal } from '@blue/data';
import type { SoundAutomationParameterSnapshot } from '../../../../../../shared/project-editor';
import {
  EditableLineCanvas,
  getJavaLineColor,
  useMeasuredElementSize,
} from '../../shared/line-editor/EditableLineCanvas';
import { AppSelect } from '../../../../AppSelect';
import { cn } from '../../../../../lib/cn';

interface SoundAutomationPanelProps {
  parameters: SoundAutomationParameterSnapshot[];
  onAutomationPatch: (
    parameterId: string,
    updates: {
      automationEnabled?: boolean;
      points?: Array<{ x: number; y: number }>;
      curve?: string;
      resolutionDecimal?: string;
    },
    metadata?: ProjectDocumentCommitMetadata,
  ) => void;
  startTimeBeats: number;
  durationBeats: number;
  cursorPhase?: number | null;
}

interface AutomationLineView {
  parameterId: string;
  name: string;
  displayName: string;
  color: number;
  min: number;
  max: number;
  rightBound: boolean;
  endPointsLinked: boolean;
  points: Array<{ x: number; y: number }>;
}

function ensureAutomationPoints(
  parameter: SoundAutomationParameterSnapshot,
): Array<{ x: number; y: number }> | undefined {
  if (parameter.points.length >= 2) return undefined;
  const fallbackY = clamp(parameter.value, parameter.minimum, parameter.maximum);
  if (parameter.points.length === 0) {
    return [
      { x: 0, y: fallbackY },
      { x: 1, y: fallbackY },
    ];
  }
  const point = parameter.points[0];
  const otherX = point.x < 1 ? 1 : 0;
  return [
    { x: point.x, y: clamp(point.y, parameter.minimum, parameter.maximum) },
    { x: otherX, y: clamp(point.y, parameter.minimum, parameter.maximum) },
  ].sort((left, right) => left.x - right.x);
}

function pointsEqual(
  left: Array<{ x: number; y: number }>,
  right: Array<{ x: number; y: number }>,
): boolean {
  if (left.length !== right.length) {
    return false;
  }

  for (let index = 0; index < left.length; index += 1) {
    const leftPoint = left[index];
    const rightPoint = right[index];
    if (!leftPoint || !rightPoint || leftPoint.x !== rightPoint.x || leftPoint.y !== rightPoint.y) {
      return false;
    }
  }

  return true;
}

export function SoundAutomationPanel({
  parameters,
  onAutomationPatch,
  startTimeBeats,
  durationBeats,
  cursorPhase,
}: SoundAutomationPanelProps): React.ReactElement {
  const sortedParameters = useMemo(
    () =>
      [...parameters].sort((left, right) => {
        const leftName = left.name || left.label || left.parameterId;
        const rightName = right.name || right.label || right.parameterId;
        return leftName.localeCompare(rightName);
      }),
    [parameters],
  );

  const lines = useMemo<AutomationLineView[]>(
    () =>
      sortedParameters
        .filter((parameter) => parameter.automationEnabled)
        .map((parameter, index) => ({
          parameterId: parameter.parameterId,
          name: parameter.name || parameter.label || parameter.parameterId,
          displayName: parameter.name || parameter.label || parameter.parameterId,
          color: getJavaLineColor(index),
          min: parameter.minimum,
          max: parameter.maximum,
          rightBound: true,
          endPointsLinked: false,
          points: (ensureAutomationPoints(parameter) ?? parameter.points).map((point) => ({
            ...point,
          })),
        })),
    [sortedParameters],
  );
  const [selectedParamId, setSelectedParamId] = useState<string | null>(
    lines[0]?.parameterId ?? null,
  );
  const selectedParameter = useMemo(
    () => sortedParameters.find((parameter) => parameter.parameterId === selectedParamId) ?? null,
    [selectedParamId, sortedParameters],
  );
  const selectedResolutionText =
    selectedParameter?.resolutionDecimal ?? String(selectedParameter?.resolution ?? '-1');
  const [resolutionDraft, setResolutionDraft] = useState(selectedResolutionText);
  const [resolutionError, setResolutionError] = useState(false);
  const hostDocument = useHostDocument();
  const [showEditDialog, setShowEditDialog] = useState(false);
  const [draftEnabledMap, setDraftEnabledMap] = useState<Record<string, boolean>>({});
  const selectedLineIndex = useMemo(() => {
    if (lines.length === 0) {
      return 0;
    }
    const index = lines.findIndex((line) => line.parameterId === selectedParamId);
    return index >= 0 ? index : 0;
  }, [lines, selectedParamId]);

  useEffect(() => {
    if (lines.length === 0) {
      setSelectedParamId(null);
      return;
    }
    if (!selectedParamId || !lines.some((line) => line.parameterId === selectedParamId)) {
      setSelectedParamId(lines[0]?.parameterId ?? null);
    }
  }, [lines, selectedParamId]);

  useEffect(() => {
    setResolutionDraft(selectedResolutionText);
    setResolutionError(false);
  }, [selectedParamId, selectedResolutionText]);

  const commitResolution = useCallback(() => {
    if (!selectedParamId) return;
    const parsed = parseJavaDecimal(resolutionDraft);
    if (!parsed.ok) {
      setResolutionError(true);
      return;
    }
    const canonicalText = parsed.value.canonicalText;
    setResolutionDraft(canonicalText);
    setResolutionError(false);
    if (canonicalText !== selectedResolutionText) {
      onAutomationPatch(selectedParamId, { resolutionDecimal: canonicalText });
    }
  }, [onAutomationPatch, resolutionDraft, selectedParamId, selectedResolutionText]);

  const handleLinesChange = useCallback(
    (nextLines: AutomationLineView[]) => {
      nextLines.forEach((nextLine, index) => {
        const previousLine = lines[index];
        if (!previousLine || previousLine.parameterId !== nextLine.parameterId) {
          onAutomationPatch(
            nextLine.parameterId,
            { points: nextLine.points.map((point) => ({ ...point })) },
            { label: 'Edit Machine automation', phase: 'single' },
          );
          return;
        }
        if (!pointsEqual(previousLine.points, nextLine.points)) {
          onAutomationPatch(
            nextLine.parameterId,
            { points: nextLine.points.map((point) => ({ ...point })) },
            { label: 'Edit Machine automation', phase: 'single' },
          );
        }
      });
    },
    [lines, onAutomationPatch],
  );

  const openEditDialog = useCallback(() => {
    const initial: Record<string, boolean> = {};
    for (const parameter of sortedParameters) {
      initial[parameter.parameterId] = parameter.automationEnabled;
    }
    setDraftEnabledMap(initial);
    setShowEditDialog(true);
  }, [sortedParameters]);

  const applyEditDialogChanges = useCallback(() => {
    for (const parameter of parameters) {
      const nextEnabled = Boolean(draftEnabledMap[parameter.parameterId]);
      if (nextEnabled === parameter.automationEnabled) continue;

      const points = nextEnabled ? ensureAutomationPoints(parameter) : undefined;
      onAutomationPatch(parameter.parameterId, {
        automationEnabled: nextEnabled,
        points,
      });
    }
    setShowEditDialog(false);
  }, [draftEnabledMap, onAutomationPatch, parameters]);

  if (parameters.length === 0) {
    return (
      <div className="flex h-full items-center justify-center text-role-body text-app-text-muted">
        No automatable parameters available.
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 flex-col bg-app-input text-app-text">
      <div className="min-h-0 flex-1">
        <SoundAutomationCanvas
          lines={lines}
          selectedLineIndex={selectedLineIndex}
          startTimeBeats={startTimeBeats}
          durationBeats={durationBeats}
          cursorPhase={cursorPhase}
          onLinesChange={handleLinesChange}
        />
      </div>
      <div className="flex items-center gap-2 border-t border-app-border bg-app-hover px-2 py-1 text-role-body text-app-text">
        <span className="text-app-text-soft">Automations</span>
        <AppSelect
          className="min-w-0 flex-1 rounded border border-app-border bg-app-surface px-2 py-1 text-role-body text-app-text-strong focus:border-app-accent focus:outline-none"
          value={selectedParamId ?? ''}
          onValueChange={setSelectedParamId}
          disabled={lines.length === 0}
          options={
            lines.length === 0
              ? [{ value: '', label: 'No automations enabled' }]
              : lines.map((line) => ({ value: line.parameterId, label: line.displayName }))
          }
        />
        {selectedParameter && (
          <label
            className="flex items-center gap-1 text-app-text-soft"
            title="Exact Java decimal resolution"
          >
            <span>Resolution</span>
            <input
              aria-label="Exact automation resolution"
              className={cn(
                'w-24 rounded border bg-app-surface px-2 py-1 text-role-body text-app-text-strong focus:border-app-accent focus:outline-none',
                resolutionError ? 'border-app-danger' : 'border-app-border',
              )}
              value={resolutionDraft}
              onChange={(event) => {
                setResolutionDraft(event.target.value);
                setResolutionError(false);
              }}
              onBlur={commitResolution}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && !event.nativeEvent.isComposing) {
                  event.preventDefault();
                  commitResolution();
                  event.currentTarget.blur();
                } else if (event.key === 'Escape') {
                  setResolutionDraft(selectedResolutionText);
                  setResolutionError(false);
                  event.currentTarget.blur();
                }
              }}
            />
          </label>
        )}
        <button
          type="button"
          className="rounded border border-app-border bg-app-surface px-3 py-1 text-role-body text-app-text-strong hover:border-app-accent"
          aria-haspopup="dialog"
          onClick={openEditDialog}
        >
          Edit
        </button>
      </div>

      {showEditDialog &&
        hostDocument &&
        createPortal(
          <div {...portalEventIsolationProps}>
            <ConfirmationDialog
              open
              title="Choose Parameters to Automate"
              actions={[
                { id: 'cancel', label: 'Cancel', intent: 'cancel' },
                { id: 'apply', label: 'OK', intent: 'primary' },
              ]}
              cancelActionId="cancel"
              initialFocusActionId="cancel"
              onDecision={(action) => {
                if (action === 'apply') applyEditDialogChanges();
                else setShowEditDialog(false);
              }}
            >
              <div className="max-h-[50vh] overflow-auto bg-app-surface">
                <table className="w-full border-collapse text-role-body text-app-text">
                  <thead>
                    <tr className="border-b border-app-border bg-app-menu">
                      <th className="px-3 py-2 text-left font-medium">Enabled</th>
                      <th className="px-3 py-2 text-left font-medium">Parameter Name</th>
                    </tr>
                  </thead>
                  <tbody>
                    {sortedParameters.map((parameter) => (
                      <tr key={parameter.parameterId} className="border-b border-app-border/40">
                        <td className="px-3 py-2">
                          <input
                            type="checkbox"
                            aria-label={parameter.name || parameter.label || parameter.parameterId}
                            checked={Boolean(draftEnabledMap[parameter.parameterId])}
                            onChange={(event) => {
                              setDraftEnabledMap((current) => ({
                                ...current,
                                [parameter.parameterId]: event.target.checked,
                              }));
                            }}
                            className="accent-app-accent"
                          />
                        </td>
                        <td className="px-3 py-2">
                          {parameter.name || parameter.label || parameter.parameterId}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </ConfirmationDialog>
          </div>,
          hostDocument.body,
        )}
    </div>
  );
}

interface SoundAutomationCanvasProps {
  lines: AutomationLineView[];
  selectedLineIndex: number;
  startTimeBeats: number;
  durationBeats: number;
  cursorPhase?: number | null;
  onLinesChange: (nextLines: AutomationLineView[]) => void;
}

function SoundAutomationCanvas({
  lines,
  selectedLineIndex,
  startTimeBeats,
  durationBeats,
  cursorPhase,
  onLinesChange,
}: SoundAutomationCanvasProps): React.ReactElement {
  const { ref: canvasHostRef, size: canvasSize } = useMeasuredElementSize<HTMLDivElement>({
    width: 720,
    height: 360,
  });
  const effectiveDuration = durationBeats > 0 ? durationBeats : 1;
  const tooltipFormatter = useCallback(
    ({
      line,
      point,
    }: {
      line: AutomationLineView;
      point: { x: number; y: number };
      lineIndex: number;
      pointIndex: number;
    }) => ({
      xText: (startTimeBeats + point.x * effectiveDuration).toFixed(3),
      yText: point.y.toFixed(4),
      ySuffix: line.displayName,
    }),
    [effectiveDuration, startTimeBeats],
  );

  return (
    <div className="flex h-full min-h-0 flex-col bg-app-canvas">
      <div className="relative h-6 border-b border-app-border bg-app-menu text-role-subheadline text-app-text-soft">
        {Array.from({ length: 7 }, (_, index) => {
          const ratio = index / 6;
          const time = startTimeBeats + ratio * effectiveDuration;
          return (
            <div key={index} className="absolute top-0 h-full" style={{ left: `${ratio * 100}%` }}>
              <div className="h-3 border-l border-app-border/70" />
              <div className="-translate-x-1/2 pl-1">{time.toFixed(2)}</div>
            </div>
          );
        })}
      </div>
      <div ref={canvasHostRef} className="min-h-0 flex-1 bg-app-canvas">
        <EditableLineCanvas
          lines={lines}
          selectedLineIndex={selectedLineIndex}
          onLinesChange={onLinesChange}
          canvasWidth={canvasSize.width}
          canvasHeight={canvasSize.height}
          interactive
          className="h-full w-full"
          backgroundColor="var(--color-app-canvas)"
          plotBackgroundColor="var(--color-app-canvas)"
          plotBorderColor="var(--color-app-text-soft)"
          tooltipFormatter={tooltipFormatter}
          playheadRatio={cursorPhase}
        />
      </div>
    </div>
  );
}
