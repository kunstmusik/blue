import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { clamp } from '@blue/data';
import { useHostDocument } from '../../../../../hooks/use-host-document';
import { HostSurfacePortal } from '../../../../host-surface/HostSurfacePortal';
import { useHostSurface } from '../../../../host-surface/use-host-surface';
import { attachHostGesture, type HostGestureDisposer } from '../../../../../lib/host-gesture';
import { registerHistoryEditorSettlement } from '../../../../../lib/history-scope-router';
import { getProjectDocumentId, useProjectStore } from '../../../../../stores/project-store';
import CommitNumberInput from '../../../../CommitNumberInput';
import { cn } from '../../../../../lib/cn';

export interface EditableLinePoint {
  x: number;
  y: number;
}

export interface EditableLineLike {
  color?: string | number;
  min?: number;
  max?: number;
  rightBound?: boolean;
  endPointsLinked?: boolean;
  varName?: string;
  name?: string;
  points: EditableLinePoint[];
}

interface PointHit {
  lineIndex: number;
  pointIndex: number;
}

interface LinePointEntry {
  point: EditableLinePoint;
  index: number;
}

interface PointerLocation {
  x: number;
  yFromTop: number;
  insetX: number;
  insetY: number;
  drawableWidth: number;
  drawableHeight: number;
}

export interface EditableLineCanvasProps<TLine extends EditableLineLike> {
  lines: TLine[];
  selectedLineIndex: number;
  onLinesChange: (nextLines: TLine[]) => void;
  canvasWidth: number;
  canvasHeight: number;
  interactive: boolean;
  locked?: boolean;
  showAxes?: boolean;
  className?: string;
  backgroundColor?: string;
  plotBackgroundColor?: string;
  plotBorderColor?: string;
  playheadRatio?: number | null;
  tooltipFormatter?: (args: {
    line: TLine;
    lineIndex: number;
    point: EditableLinePoint;
    pointIndex: number;
  }) => {
    xText?: string;
    yText?: string;
    ySuffix?: string | null;
  };
}

const AXIS_PAD_L = 44;
const AXIS_PAD_R = 16;
const AXIS_PAD_T = 12;
const AXIS_PAD_B = 24;
const INSET = 5;

export const JAVA_LINE_COLOR_PALETTE = [
  0x20dd00, 0x0000ff, 0xffa500, 0x008b00, 0xff00ff, 0xcd3700, 0x68228b, 0x00688b, 0x2f4f4f,
  0xcd1076, 0x8b6914, 0x458b74, 0x8b4513, 0x4169e1, 0x8b7d6b, 0x000080, 0x7cfc00, 0x483d8b,
  0xffd700, 0x838b8b, 0x8b1a1a, 0x7fff00, 0x8b2323, 0x8b7355, 0x458b74, 0xfa8072, 0x8b3e2f,
  0x008b8b, 0x458b00, 0xa020f0,
];

export function getJavaLineColor(index: number): number {
  return (
    JAVA_LINE_COLOR_PALETTE[index % JAVA_LINE_COLOR_PALETTE.length] ?? JAVA_LINE_COLOR_PALETTE[0]!
  );
}

export function cloneEditableLines<TLine extends EditableLineLike>(lines: TLine[]): TLine[] {
  return lines.map((line) => ({
    ...line,
    points: line.points.map((point) => ({ ...point })),
  }));
}

export function normalizeLineColor(
  color: string | number | undefined,
  fallback = '#808080',
): string {
  if (typeof color === 'number' && Number.isFinite(color)) {
    const rgb = (color >>> 0) & 0x00ffffff;
    return `#${rgb.toString(16).padStart(6, '0')}`;
  }
  if (typeof color !== 'string') {
    return fallback;
  }
  const trimmed = color.trim();
  if (/^-?\d+$/.test(trimmed)) {
    const rgb = (parseInt(trimmed, 10) >>> 0) & 0x00ffffff;
    return `#${rgb.toString(16).padStart(6, '0')}`;
  }
  if (/^#[0-9a-fA-F]{6}$/.test(trimmed)) {
    return trimmed;
  }
  return fallback;
}

export function cssHexToLineColor(color: string): number {
  return parseInt(color.replace('#', ''), 16);
}

export function lineMinimum(line: EditableLineLike): number {
  return typeof line.min === 'number' ? line.min : 0;
}

export function lineMaximum(line: EditableLineLike): number {
  return typeof line.max === 'number' ? line.max : 1;
}

function lineRange(line: EditableLineLike): number {
  const range = lineMaximum(line) - lineMinimum(line);
  return range === 0 ? 1 : range;
}

function darkenColor(color: string, ratio = 0.7): string {
  const hex = color.replace('#', '');
  if (!/^[0-9a-fA-F]{6}$/.test(hex)) {
    return color;
  }
  const red = Math.floor(parseInt(hex.slice(0, 2), 16) * ratio);
  const green = Math.floor(parseInt(hex.slice(2, 4), 16) * ratio);
  const blue = Math.floor(parseInt(hex.slice(4, 6), 16) * ratio);
  return `#${red.toString(16).padStart(2, '0')}${green.toString(16).padStart(2, '0')}${blue.toString(16).padStart(2, '0')}`;
}

function pointValueToCanvasY(line: EditableLineLike, y: number, plotHeight: number): number {
  const normalized = clamp((y - lineMinimum(line)) / lineRange(line), 0, 1);
  return (1 - normalized) * plotHeight;
}

function canvasYToPointValue(line: EditableLineLike, yFromTop: number): number {
  return lineMinimum(line) + (1 - yFromTop) * lineRange(line);
}

function getSortedPointEntries(line: EditableLineLike): LinePointEntry[] {
  return line.points
    .map((point, index) => ({ point, index }))
    .sort((left, right) => left.point.x - right.point.x);
}

function getLinePointY(line: EditableLineLike, x: number): number {
  if (line.points.length === 0) {
    return lineMinimum(line) + lineRange(line) * 0.5;
  }
  if (x <= line.points[0]!.x) {
    return line.points[0]!.y;
  }
  const lastPoint = line.points[line.points.length - 1]!;
  if (x >= lastPoint.x) {
    return lastPoint.y;
  }

  for (let index = 0; index < line.points.length - 1; index++) {
    const currentPoint = line.points[index]!;
    const nextPoint = line.points[index + 1]!;
    if (x >= currentPoint.x && x <= nextPoint.x) {
      const span = nextPoint.x - currentPoint.x || 1;
      const ratio = (x - currentPoint.x) / span;
      return currentPoint.y + ratio * (nextPoint.y - currentPoint.y);
    }
  }

  return lastPoint.y;
}

function insertPoint<TLine extends EditableLineLike>(
  line: TLine,
  x: number,
  y: number,
): { line: TLine; index: number } {
  const point = { x, y };
  const nextPoints = [...line.points];
  let insertIndex = nextPoints.length;

  for (let index = 0; index < nextPoints.length; index++) {
    if (x <= nextPoints[index]!.x) {
      insertIndex = index;
      break;
    }
  }

  nextPoints.splice(insertIndex, 0, point);
  return {
    line: { ...line, points: nextPoints },
    index: insertIndex,
  };
}

function movePoint<TLine extends EditableLineLike>(
  line: TLine,
  pointIndex: number,
  x: number,
  y: number,
): TLine {
  const nextLine = cloneEditableLines([line])[0]!;
  const previousPoint = pointIndex > 0 ? nextLine.points[pointIndex - 1] : undefined;
  const nextPoint =
    pointIndex < nextLine.points.length - 1 ? nextLine.points[pointIndex + 1] : undefined;
  const isFirstPoint = pointIndex === 0;
  const isLastPoint = pointIndex === nextLine.points.length - 1;

  const minX = previousPoint ? previousPoint.x : 0;
  const maxX = nextPoint ? nextPoint.x : 1;
  let nextX = clamp(x, minX, maxX);
  if (isFirstPoint) {
    nextX = 0;
  } else if (isLastPoint && (line.rightBound ?? false)) {
    nextX = 1;
  }

  nextLine.points[pointIndex] = {
    x: nextX,
    y: clamp(y, lineMinimum(line), lineMaximum(line)),
  };

  if (nextLine.endPointsLinked && nextLine.points.length >= 2) {
    const firstPoint = nextLine.points[0]!;
    const lastPoint = nextLine.points[nextLine.points.length - 1]!;
    if (pointIndex === 0) {
      nextLine.points[nextLine.points.length - 1] = { ...lastPoint, y: firstPoint.y };
    } else if (pointIndex === nextLine.points.length - 1) {
      nextLine.points[0] = { ...firstPoint, y: lastPoint.y };
    }
  }

  return nextLine;
}

function formatAxisValue(value: number): string {
  const fixed = value.toFixed(3);
  return fixed.replace(/\.0+$/, '').replace(/(\.\d*?)0+$/, '$1');
}

export function areLinesEqual<TLine extends EditableLineLike>(a: TLine[], b: TLine[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const lineA = a[i]!;
    const lineB = b[i]!;
    if (lineA.points.length !== lineB.points.length) return false;
    for (let p = 0; p < lineA.points.length; p++) {
      const ptA = lineA.points[p]!;
      const ptB = lineB.points[p]!;
      if (Math.abs(ptA.x - ptB.x) > 1e-6 || Math.abs(ptA.y - ptB.y) > 1e-6) {
        return false;
      }
    }
  }
  return true;
}

export function useMeasuredElementSize<TElement extends HTMLElement>(fallback: {
  width: number;
  height: number;
}) {
  const ref = useRef<TElement | null>(null);
  const [size, setSize] = useState(fallback);

  useEffect(() => {
    const element = ref.current;
    if (!element) {
      return undefined;
    }

    const measure = () => {
      const rect = element.getBoundingClientRect();
      const width = Math.max(1, Math.round(rect.width));
      const height = Math.max(1, Math.round(rect.height));
      setSize((current) =>
        current.width === width && current.height === height ? current : { width, height },
      );
    };

    measure();

    if (typeof ResizeObserver === 'undefined') {
      window.addEventListener('resize', measure);
      return () => {
        window.removeEventListener('resize', measure);
      };
    }

    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, [fallback.height, fallback.width]);

  return { ref, size };
}

export function EditableLineCanvas<TLine extends EditableLineLike>({
  lines,
  selectedLineIndex,
  onLinesChange,
  canvasWidth,
  canvasHeight,
  interactive,
  locked = false,
  showAxes = false,
  className,
  backgroundColor = 'var(--color-app-input)',
  plotBackgroundColor = 'var(--color-app-canvas)',
  plotBorderColor = 'var(--color-app-text-soft)',
  playheadRatio,
  tooltipFormatter,
}: EditableLineCanvasProps<TLine>): React.ReactElement {
  const [draftLines, setDraftLines] = useState<TLine[] | null>(null);
  const draftLinesRef = useRef<TLine[] | null>(null);
  const hostGestureDisposerRef = useRef<HostGestureDisposer | null>(null);
  const unregisterSettlementRef = useRef<(() => void) | null>(null);
  const gestureFenceRef = useRef<{
    docId: string;
    sessionId: number;
    lineIndex: number;
    varName?: string;
    baseline: string;
  } | null>(null);

  const isGestureFencedValid = useCallback(() => {
    const fence = gestureFenceRef.current;
    if (!fence) return true;
    const currentDocId = getProjectDocumentId() ?? '';
    const currentSessionId = useProjectStore?.getState?.()?.sessionId;
    if (fence.docId && currentDocId && currentDocId !== fence.docId) return false;
    if (
      fence.sessionId !== undefined &&
      currentSessionId !== undefined &&
      currentSessionId !== fence.sessionId
    )
      return false;
    const targetLine = linesRef.current[fence.lineIndex];
    if (!targetLine) return false;
    if (fence.varName !== undefined && targetLine.varName !== fence.varName) return false;
    if (JSON.stringify(targetLine) !== fence.baseline) return false;
    return true;
  }, []);

  const endHostGesture = useCallback(() => {
    unregisterSettlementRef.current?.();
    unregisterSettlementRef.current = null;
    gestureFenceRef.current = null;
    if (hostGestureDisposerRef.current) {
      hostGestureDisposerRef.current();
      hostGestureDisposerRef.current = null;
    }
    dragRef.current = null;
    draftLinesRef.current = null;
    setDraftLines(null);
    setHoverPoint(null);
  }, []);

  const effectiveLines = draftLines ?? lines;
  const activeLineIndex =
    selectedLineIndex >= 0 && selectedLineIndex < effectiveLines.length ? selectedLineIndex : 0;
  const currentLine = effectiveLines[activeLineIndex] ?? null;
  const svgRef = useRef<SVGSVGElement | null>(null);
  const linesRef = useRef(lines);
  const onLinesChangeRef = useRef(onLinesChange);
  const selectedLineIndexRef = useRef(activeLineIndex);
  const dragRef = useRef<PointHit | null>(null);
  const [hoverPoint, setHoverPoint] = useState<PointHit | null>(null);
  const [contextMenuPosition, setContextMenuPosition] = useState<{ x: number; y: number } | null>(
    null,
  );
  const [showPointEditor, setShowPointEditor] = useState(false);
  // Floating workbench panels live in a popout document while sharing this
  // renderer context; overlays and their dismissal listeners must bind to the
  // window that hosts this canvas, not the module-global one.
  const hostDocument = useHostDocument();
  const hostWindow = hostDocument?.defaultView ?? null;
  // Context menu runs on the shared host-surface policy: host-realm portal,
  // measured flip/shift inside the host viewport, host-bound dismissal, and
  // close-on-host-scroll (spec FR-003/FR-005/FR-006).
  const menuAnchor = contextMenuPosition
    ? { type: 'point' as const, x: contextMenuPosition.x, y: contextMenuPosition.y }
    : null;
  const menuSurface = useHostSurface(menuAnchor, {
    kind: 'menu',
    onDismiss: () => setContextMenuPosition(null),
  });

  linesRef.current = lines;
  onLinesChangeRef.current = onLinesChange;
  selectedLineIndexRef.current = activeLineIndex;

  const getGestureCommit = useCallback(() => {
    const fence = gestureFenceRef.current;
    const editedLine = fence && draftLinesRef.current?.[fence.lineIndex];
    if (!fence || !editedLine || !isGestureFencedValid()) return null;
    const next = cloneEditableLines(linesRef.current);
    next[fence.lineIndex] = editedLine;
    return areLinesEqual(next, linesRef.current) ? null : next;
  }, [isGestureFencedValid]);

  useEffect(() => {
    setHoverPoint(null);
    endHostGesture();
    dragRef.current = null;
    draftLinesRef.current = null;
    setDraftLines(null);
  }, [activeLineIndex, endHostGesture]);

  useEffect(() => {
    return () => {
      endHostGesture();
      dragRef.current = null;
      draftLinesRef.current = null;
    };
  }, [endHostGesture]);

  useEffect(() => {
    if (dragRef.current !== null && !isGestureFencedValid()) {
      endHostGesture();
    }
  }, [lines, selectedLineIndex, isGestureFencedValid, endHostGesture]);

  useEffect(() => {
    if (!locked) {
      return;
    }
    setContextMenuPosition(null);
    setShowPointEditor(false);
  }, [locked]);

  useEffect(() => {
    if (!showPointEditor || !hostWindow) {
      return undefined;
    }

    const handleEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        setShowPointEditor(false);
      }
    };

    hostWindow.addEventListener('keydown', handleEscape);

    return () => {
      hostWindow.removeEventListener('keydown', handleEscape);
    };
  }, [showPointEditor, hostWindow]);

  const plotLeft = showAxes ? AXIS_PAD_L : INSET;
  const plotRight = showAxes ? AXIS_PAD_R : INSET;
  const plotTop = showAxes ? AXIS_PAD_T : INSET;
  const plotBottom = showAxes ? AXIS_PAD_B : INSET;
  const plotWidth = Math.max(1, canvasWidth - plotLeft - plotRight);
  const plotHeight = Math.max(1, canvasHeight - plotTop - plotBottom);

  const commitLines = useCallback((nextLines: TLine[]) => {
    onLinesChangeRef.current(nextLines);
  }, []);

  const getPointFromEvent = useCallback(
    (clientX: number, clientY: number): PointerLocation | null => {
      const svg = svgRef.current;
      if (!svg) {
        return null;
      }
      const rect = svg.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) {
        return null;
      }

      const insetX = (plotLeft / canvasWidth) * rect.width;
      const insetY = (plotTop / canvasHeight) * rect.height;
      const drawableWidth = Math.max(
        1,
        rect.width - insetX - (plotRight / canvasWidth) * rect.width,
      );
      const drawableHeight = Math.max(
        1,
        rect.height - insetY - (plotBottom / canvasHeight) * rect.height,
      );

      return {
        x: clamp((clientX - rect.left - insetX) / drawableWidth, 0, 1),
        yFromTop: clamp((clientY - rect.top - insetY) / drawableHeight, 0, 1),
        insetX,
        insetY,
        drawableWidth,
        drawableHeight,
      };
    },
    [canvasHeight, canvasWidth, plotBottom, plotLeft, plotRight, plotTop],
  );

  const findPointHit = useCallback(
    (clientX: number, clientY: number): PointHit | null => {
      const currentLines = draftLinesRef.current ?? linesRef.current;
      const line = currentLines[selectedLineIndexRef.current];
      if (!line) {
        return null;
      }
      const coords = getPointFromEvent(clientX, clientY);
      if (!coords) {
        return null;
      }

      const entries = getSortedPointEntries(line);
      for (const entry of entries) {
        const px = coords.insetX + entry.point.x * coords.drawableWidth;
        const py = coords.insetY + pointValueToCanvasY(line, entry.point.y, coords.drawableHeight);
        const dx = px - (coords.insetX + coords.x * coords.drawableWidth);
        const dy = py - (coords.insetY + coords.yFromTop * coords.drawableHeight);
        if (Math.hypot(dx, dy) <= 8) {
          return { lineIndex: selectedLineIndexRef.current, pointIndex: entry.index };
        }
      }

      return null;
    },
    [getPointFromEvent],
  );

  const openPointEditor = useCallback(() => {
    if (locked) {
      return;
    }
    setShowPointEditor(true);
  }, [locked]);

  const resetCurrentLine = useCallback(() => {
    if (locked) {
      return;
    }
    const line = linesRef.current[selectedLineIndexRef.current];
    if (!line) {
      return;
    }
    const resetY = clamp(0.5, lineMinimum(line), lineMaximum(line));
    const points: EditableLinePoint[] = [{ x: 0, y: resetY }];
    if (line.rightBound ?? false) {
      points.push({ x: 1, y: resetY });
    }

    const nextLines = cloneEditableLines(linesRef.current);
    nextLines[selectedLineIndexRef.current] = {
      ...nextLines[selectedLineIndexRef.current]!,
      points,
    };
    setHoverPoint(null);
    commitLines(nextLines);
  }, [commitLines, locked]);

  const commitCell = useCallback(
    (sortedIndex: number, field: 'x' | 'y', parsed: number) => {
      if (locked) return;
      const line = linesRef.current[selectedLineIndexRef.current];
      if (!line) return;

      if (!Number.isFinite(parsed)) return;

      const currentSorted = getSortedPointEntries(line);
      const entry = currentSorted[sortedIndex];
      if (!entry) return;

      if (field === 'x') {
        const isRightBound = line.rightBound ?? false;
        if (sortedIndex === 0 || (isRightBound && sortedIndex === currentSorted.length - 1)) {
          return;
        }
        const prevX = sortedIndex > 0 ? currentSorted[sortedIndex - 1]!.point.x : 0;
        const nextX =
          sortedIndex < currentSorted.length - 1 ? currentSorted[sortedIndex + 1]!.point.x : 1;
        const clampedX = clamp(parsed, prevX, nextX);

        const nextLines = cloneEditableLines(linesRef.current);
        const targetLine = nextLines[selectedLineIndexRef.current];
        if (!targetLine) return;
        nextLines[selectedLineIndexRef.current] = movePoint(
          targetLine,
          entry.index,
          clampedX,
          entry.point.y,
        );
        commitLines(nextLines);
      } else {
        const min = lineMinimum(line);
        const max = lineMaximum(line);
        if (parsed < min || parsed > max) {
          return;
        }

        const nextLines = cloneEditableLines(linesRef.current);
        const targetLine = nextLines[selectedLineIndexRef.current];
        if (!targetLine) return;
        nextLines[selectedLineIndexRef.current] = movePoint(
          targetLine,
          entry.index,
          entry.point.x,
          parsed,
        );
        commitLines(nextLines);
      }
    },
    [commitLines, locked],
  );

  const handleCanvasMouseDown = useCallback(
    (event: React.MouseEvent<SVGSVGElement>) => {
      if (event.button !== 0) {
        return;
      }
      if (!interactive || !currentLine) {
        return;
      }

      setContextMenuPosition(null);

      const hit = findPointHit(event.clientX, event.clientY);
      if (hit) {
        event.preventDefault();
        event.stopPropagation();
        endHostGesture();

        const draft = cloneEditableLines(linesRef.current);
        draftLinesRef.current = draft;
        setDraftLines(draft);
        setHoverPoint(hit);
        dragRef.current = hit;

        const pressedSvg = event.currentTarget ?? svgRef.current;
        const targetDoc =
          pressedSvg?.ownerDocument ??
          hostDocument ??
          (typeof document !== 'undefined' ? document : null);
        const targetWin =
          targetDoc?.defaultView ?? hostWindow ?? (typeof window !== 'undefined' ? window : null);

        const docId = getProjectDocumentId() ?? '';
        const sessionId = useProjectStore?.getState?.()?.sessionId ?? 0;
        gestureFenceRef.current = {
          docId,
          sessionId,
          lineIndex: hit.lineIndex,
          varName: draft[hit.lineIndex]?.varName,
          baseline: JSON.stringify(linesRef.current[hit.lineIndex]),
        };

        if (targetDoc) {
          unregisterSettlementRef.current = registerHistoryEditorSettlement(targetDoc, async () => {
            unregisterSettlementRef.current?.();
            unregisterSettlementRef.current = null;
            if (hostGestureDisposerRef.current) {
              hostGestureDisposerRef.current();
              hostGestureDisposerRef.current = null;
            }
            const finalLines = getGestureCommit();
            endHostGesture();
            if (finalLines) {
              commitLines(finalLines);
            }
            return useProjectStore?.getState?.()?.flushPendingPatches?.();
          });
        }

        const disposer = attachHostGesture({
          host: pressedSvg,
          hostDocument: targetDoc,
          hostWindow: targetWin,
          onMove: (moveEvent) => {
            if (!isGestureFencedValid()) {
              endHostGesture();
              return;
            }
            const drag = dragRef.current;
            if (!drag || !draftLinesRef.current) return;
            const pt = getPointFromEvent(
              (moveEvent as MouseEvent).clientX,
              (moveEvent as MouseEvent).clientY,
            );
            if (!pt) return;
            const targetLine = draftLinesRef.current[drag.lineIndex];
            if (!targetLine) return;
            const y = canvasYToPointValue(targetLine, pt.yFromTop);
            draftLinesRef.current[drag.lineIndex] = movePoint(targetLine, drag.pointIndex, pt.x, y);
            setHoverPoint({ lineIndex: drag.lineIndex, pointIndex: drag.pointIndex });
            setDraftLines([...draftLinesRef.current]);
          },
          onRelease: () => {
            unregisterSettlementRef.current?.();
            unregisterSettlementRef.current = null;
            hostGestureDisposerRef.current = null;
            const finalLines = getGestureCommit();
            gestureFenceRef.current = null;
            dragRef.current = null;
            draftLinesRef.current = null;
            setDraftLines(null);
            if (finalLines) {
              commitLines(finalLines);
            }
          },
          onEscape: () => {
            endHostGesture();
          },
          onBlur: () => {
            endHostGesture();
          },
          onCancel: () => {
            endHostGesture();
          },
        });
        hostGestureDisposerRef.current = disposer;
        return;
      }

      if (locked) {
        return;
      }

      const point = getPointFromEvent(event.clientX, event.clientY);
      if (!point) {
        return;
      }

      event.preventDefault();
      event.stopPropagation();
      endHostGesture();

      const startY = event.altKey
        ? getLinePointY(currentLine, point.x)
        : canvasYToPointValue(currentLine, point.yFromTop);
      const draft = cloneEditableLines(linesRef.current);
      const targetLine = draft[selectedLineIndexRef.current];
      if (!targetLine) {
        return;
      }
      const inserted = insertPoint(
        targetLine,
        point.x,
        clamp(startY, lineMinimum(targetLine), lineMaximum(targetLine)),
      );
      draft[selectedLineIndexRef.current] = inserted.line;
      draftLinesRef.current = draft;
      setDraftLines(draft);
      setHoverPoint({ lineIndex: selectedLineIndexRef.current, pointIndex: inserted.index });
      dragRef.current = { lineIndex: selectedLineIndexRef.current, pointIndex: inserted.index };

      const pressedSvg = event.currentTarget ?? svgRef.current;
      const targetDoc =
        pressedSvg?.ownerDocument ??
        hostDocument ??
        (typeof document !== 'undefined' ? document : null);
      const targetWin =
        targetDoc?.defaultView ?? hostWindow ?? (typeof window !== 'undefined' ? window : null);

      const docId = getProjectDocumentId() ?? '';
      const sessionId = useProjectStore?.getState?.()?.sessionId ?? 0;
      gestureFenceRef.current = {
        docId,
        sessionId,
        lineIndex: selectedLineIndexRef.current,
        varName: draft[selectedLineIndexRef.current]?.varName,
        baseline: JSON.stringify(linesRef.current[selectedLineIndexRef.current]),
      };

      if (targetDoc) {
        unregisterSettlementRef.current = registerHistoryEditorSettlement(targetDoc, async () => {
          unregisterSettlementRef.current?.();
          unregisterSettlementRef.current = null;
          if (hostGestureDisposerRef.current) {
            hostGestureDisposerRef.current();
            hostGestureDisposerRef.current = null;
          }
          const finalLines = getGestureCommit();
          endHostGesture();
          if (finalLines) {
            commitLines(finalLines);
          }
          return useProjectStore?.getState?.()?.flushPendingPatches?.();
        });
      }

      const disposer = attachHostGesture({
        host: pressedSvg,
        hostDocument: targetDoc,
        hostWindow: targetWin,
        onMove: (moveEvent) => {
          if (!isGestureFencedValid()) {
            endHostGesture();
            return;
          }
          const drag = dragRef.current;
          if (!drag || !draftLinesRef.current) return;
          const pt = getPointFromEvent(
            (moveEvent as MouseEvent).clientX,
            (moveEvent as MouseEvent).clientY,
          );
          if (!pt) return;
          const target = draftLinesRef.current[drag.lineIndex];
          if (!target) return;
          const y = canvasYToPointValue(target, pt.yFromTop);
          draftLinesRef.current[drag.lineIndex] = movePoint(target, drag.pointIndex, pt.x, y);
          setHoverPoint({ lineIndex: drag.lineIndex, pointIndex: drag.pointIndex });
          setDraftLines([...draftLinesRef.current]);
        },
        onRelease: () => {
          unregisterSettlementRef.current?.();
          unregisterSettlementRef.current = null;
          hostGestureDisposerRef.current = null;
          const finalLines = getGestureCommit();
          gestureFenceRef.current = null;
          dragRef.current = null;
          draftLinesRef.current = null;
          setDraftLines(null);
          if (finalLines) {
            commitLines(finalLines);
          }
        },
        onEscape: () => {
          endHostGesture();
        },
        onBlur: () => {
          endHostGesture();
        },
        onCancel: () => {
          endHostGesture();
        },
      });
      hostGestureDisposerRef.current = disposer;
    },
    [
      commitLines,
      currentLine,
      endHostGesture,
      findPointHit,
      getPointFromEvent,
      getGestureCommit,
      interactive,
      isGestureFencedValid,
      locked,
    ],
  );

  const handleCanvasMouseMove = useCallback(
    (event: React.MouseEvent<SVGSVGElement>) => {
      if (!interactive || !currentLine || dragRef.current) {
        return;
      }
      setHoverPoint(findPointHit(event.clientX, event.clientY));
    },
    [currentLine, findPointHit, interactive],
  );

  const handleContextMenu = useCallback(
    (event: React.MouseEvent<SVGSVGElement>) => {
      if (!interactive || !currentLine) {
        return;
      }

      event.preventDefault();
      event.stopPropagation();

      if (locked) {
        setContextMenuPosition(null);
        return;
      }

      const hit = findPointHit(event.clientX, event.clientY);
      if (hit) {
        const line = linesRef.current[hit.lineIndex];
        if (!line) {
          return;
        }
        const sortedEntries = getSortedPointEntries(line);
        const sortedPointIndex = sortedEntries.findIndex((entry) => entry.index === hit.pointIndex);
        if (sortedPointIndex > 0 && sortedPointIndex < sortedEntries.length - 1) {
          const nextLines = cloneEditableLines(linesRef.current);
          nextLines[hit.lineIndex]!.points.splice(hit.pointIndex, 1);
          setHoverPoint(null);
          commitLines(nextLines);
        }
        return;
      }

      setContextMenuPosition({ x: event.clientX, y: event.clientY });
    },
    [commitLines, currentLine, findPointHit, interactive, locked],
  );

  const hoverTooltip = useMemo(() => {
    if (!hoverPoint) {
      return null;
    }
    const line = lines[hoverPoint.lineIndex];
    const point = line?.points[hoverPoint.pointIndex];
    const svg = svgRef.current;
    if (!line || !point || !svg) {
      return null;
    }
    const rect = svg.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) {
      return null;
    }

    const insetX = (plotLeft / canvasWidth) * rect.width;
    const insetY = (plotTop / canvasHeight) * rect.height;
    const drawableWidth = Math.max(1, rect.width - insetX - (plotRight / canvasWidth) * rect.width);
    const drawableHeight = Math.max(
      1,
      rect.height - insetY - (plotBottom / canvasHeight) * rect.height,
    );
    const formattedTooltip = tooltipFormatter?.({
      line,
      lineIndex: hoverPoint.lineIndex,
      point,
      pointIndex: hoverPoint.pointIndex,
    });
    return {
      pointX: rect.left + insetX + point.x * drawableWidth,
      pointY: rect.top + insetY + pointValueToCanvasY(line, point.y, drawableHeight),
      xText: formattedTooltip?.xText ?? point.x.toFixed(4),
      yText: formattedTooltip?.yText ?? point.y.toFixed(4),
      ySuffix: formattedTooltip?.ySuffix ?? null,
    };
  }, [
    canvasHeight,
    canvasWidth,
    hoverPoint,
    lines,
    plotBottom,
    plotLeft,
    plotRight,
    plotTop,
    tooltipFormatter,
  ]);

  // Tooltip rides the same host-surface policy as the menu: measured size
  // (no hard-coded dimensions), flip/shift inside the host viewport, and
  // anchor-following during point drags (spec FR-003/FR-005, SC-001).
  const tooltipAnchor = hoverTooltip
    ? {
        type: 'rect' as const,
        getRect: () => ({
          left: hoverTooltip.pointX,
          right: hoverTooltip.pointX,
          top: hoverTooltip.pointY,
          bottom: hoverTooltip.pointY,
        }),
      }
    : null;
  const tooltipSurface = useHostSurface(tooltipAnchor, {
    kind: 'tooltip',
    gap: 10,
    placement: 'top',
  });

  const axisTicks = 4;
  const axisMin = currentLine ? lineMinimum(currentLine) : 0;
  const axisMax = currentLine ? lineMaximum(currentLine) : 1;

  return (
    <>
      <div className={className}>
        <svg
          ref={svgRef}
          viewBox={`0 0 ${canvasWidth} ${canvasHeight}`}
          className="block h-full w-full"
          style={{ cursor: interactive && !locked ? 'crosshair' : 'default' }}
          onMouseDown={handleCanvasMouseDown}
          onMouseMove={handleCanvasMouseMove}
          onMouseLeave={() => {
            if (!dragRef.current) {
              setHoverPoint(null);
            }
          }}
          onContextMenu={handleContextMenu}
        >
          <rect x={0} y={0} width={canvasWidth} height={canvasHeight} fill={backgroundColor} />
          <rect
            x={plotLeft}
            y={plotTop}
            width={plotWidth}
            height={plotHeight}
            fill={plotBackgroundColor}
            stroke={plotBorderColor}
            strokeWidth={1}
            vectorEffect="non-scaling-stroke"
          />

          {playheadRatio != null && (
            <line
              data-testid="automation-playhead"
              x1={plotLeft + plotWidth * playheadRatio}
              x2={plotLeft + plotWidth * playheadRatio}
              y1={plotTop}
              y2={plotTop + plotHeight}
              stroke="var(--color-app-accent)"
              vectorEffect="non-scaling-stroke"
              pointerEvents="none"
            />
          )}
          {showAxes && (
            <g className="pointer-events-none">
              {Array.from({ length: axisTicks + 1 }, (_, index) => {
                const ratio = index / axisTicks;
                const y = plotTop + ratio * plotHeight;
                const value = axisMax - (axisMax - axisMin) * ratio;
                return (
                  <g key={`y-${index}`}>
                    <line
                      x1={plotLeft}
                      y1={y}
                      x2={plotLeft + plotWidth}
                      y2={y}
                      stroke="#263246"
                      strokeWidth={1}
                      vectorEffect="non-scaling-stroke"
                    />
                    <text
                      x={plotLeft - 4}
                      y={y}
                      fill="#74829c"
                      fontFamily="monospace"
                      className="text-role-subheadline"
                      textAnchor="end"
                      dominantBaseline="middle"
                    >
                      {formatAxisValue(value)}
                    </text>
                  </g>
                );
              })}
              {Array.from({ length: axisTicks + 1 }, (_, index) => {
                const ratio = index / axisTicks;
                const x = plotLeft + ratio * plotWidth;
                return (
                  <g key={`x-${index}`}>
                    <line
                      x1={x}
                      y1={plotTop}
                      x2={x}
                      y2={plotTop + plotHeight}
                      stroke="#263246"
                      strokeWidth={1}
                      vectorEffect="non-scaling-stroke"
                    />
                    <text
                      x={x}
                      y={plotTop + plotHeight + 5}
                      fill="#74829c"
                      fontFamily="monospace"
                      className="text-role-subheadline"
                      textAnchor="middle"
                      dominantBaseline="hanging"
                    >
                      {formatAxisValue(ratio)}
                    </text>
                  </g>
                );
              })}
            </g>
          )}

          {effectiveLines.map((line, lineIndex) => {
            if (lineIndex === activeLineIndex) {
              return null;
            }
            if (!line.points || line.points.length === 0) {
              return null;
            }

            const baseColor = normalizeLineColor(
              line.color,
              normalizeLineColor(getJavaLineColor(lineIndex)),
            );
            const strokeColor = darkenColor(baseColor);
            const sortedEntries = getSortedPointEntries(line);
            const polylinePoints = sortedEntries
              .map(
                (entry) =>
                  `${plotLeft + entry.point.x * plotWidth},${plotTop + pointValueToCanvasY(line, entry.point.y, plotHeight)}`,
              )
              .join(' ');

            return (
              <g key={`${line.varName ?? line.name ?? lineIndex}`}>
                {sortedEntries.length >= 2 && (
                  <polyline
                    points={polylinePoints}
                    fill="none"
                    stroke={strokeColor}
                    strokeWidth={1.8}
                    strokeLinejoin="round"
                    vectorEffect="non-scaling-stroke"
                  />
                )}
              </g>
            );
          })}
          {currentLine &&
            currentLine.points.length > 0 &&
            (() => {
              const lineIndex = activeLineIndex;
              const line = currentLine;
              const baseColor = normalizeLineColor(
                line.color,
                normalizeLineColor(getJavaLineColor(lineIndex)),
              );
              const sortedEntries = getSortedPointEntries(line);
              const polylinePoints = sortedEntries
                .map(
                  (entry) =>
                    `${plotLeft + entry.point.x * plotWidth},${plotTop + pointValueToCanvasY(line, entry.point.y, plotHeight)}`,
                )
                .join(' ');

              return (
                <g key={`selected-${line.varName ?? line.name ?? lineIndex}`}>
                  {sortedEntries.length >= 2 && (
                    <polyline
                      points={polylinePoints}
                      fill="none"
                      stroke={baseColor}
                      strokeWidth={2.2}
                      strokeLinejoin="round"
                      vectorEffect="non-scaling-stroke"
                    />
                  )}
                  {sortedEntries.map((entry) => {
                    const isHovered =
                      hoverPoint?.lineIndex === lineIndex && hoverPoint.pointIndex === entry.index;
                    return (
                      <circle
                        key={`${lineIndex}-${entry.index}`}
                        cx={plotLeft + entry.point.x * plotWidth}
                        cy={plotTop + pointValueToCanvasY(line, entry.point.y, plotHeight)}
                        r={isHovered ? 4 : 3.5}
                        fill="#000000"
                        stroke={isHovered ? '#ff4d4f' : baseColor}
                        strokeWidth={1.2}
                        vectorEffect="non-scaling-stroke"
                      />
                    );
                  })}
                </g>
              );
            })()}
        </svg>
      </div>

      <HostSurfacePortal
        session={menuSurface}
        role="menu"
        className="z-50 min-w-36 rounded border border-app-border bg-app-menu py-1 text-role-body text-app-text-strong shadow-xl"
      >
        <button
          type="button"
          className="block w-full px-3 py-1 text-left hover:bg-app-hover"
          onClick={() => {
            setContextMenuPosition(null);
            openPointEditor();
          }}
        >
          Edit Points
        </button>
        <button
          type="button"
          className="block w-full px-3 py-1 text-left hover:bg-app-hover"
          onClick={() => {
            setContextMenuPosition(null);
            resetCurrentLine();
          }}
        >
          Reset Line
        </button>
      </HostSurfacePortal>

      {hoverTooltip && (
        <HostSurfacePortal
          session={tooltipSurface}
          interactive={false}
          className="z-50 min-w-32 rounded border border-app-border bg-app-input px-3 py-2 font-mono text-role-subheadline text-app-text-strong shadow-lg"
        >
          <div>x: {hoverTooltip.xText}</div>
          <div>
            y: {hoverTooltip.yText}
            {hoverTooltip.ySuffix ? ` ${hoverTooltip.ySuffix}` : ''}
          </div>
        </HostSurfacePortal>
      )}

      {showPointEditor &&
        currentLine &&
        (() => {
          const sortedEntries = getSortedPointEntries(currentLine);
          const isRightBound = currentLine.rightBound ?? false;
          const closeEditor = () => {
            setShowPointEditor(false);
          };

          return (
            <div
              className="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
              onClick={closeEditor}
            >
              <div
                className="overflow-hidden rounded border border-app-border bg-app-hover shadow-xl"
                style={{ width: 400, maxHeight: 300 }}
                onClick={(event) => event.stopPropagation()}
              >
                <div className="border-b border-app-border px-4 py-2 text-role-headline font-bold text-app-text-strong">
                  Line Point Editor
                </div>
                <div className="overflow-auto bg-black" style={{ maxHeight: 230 }}>
                  <table className="w-full border-collapse text-role-body text-app-text">
                    <thead>
                      <tr className="border-b border-app-border bg-app-menu">
                        <th className="px-2 py-1 text-left font-medium">x</th>
                        <th className="px-2 py-1 text-left font-medium">y</th>
                      </tr>
                    </thead>
                    <tbody>
                      {sortedEntries.map((entry, sortedIndex) => {
                        const xReadOnly =
                          sortedIndex === 0 ||
                          (isRightBound && sortedIndex === sortedEntries.length - 1);
                        const prevX = sortedIndex > 0 ? sortedEntries[sortedIndex - 1]!.point.x : 0;
                        const nextX =
                          sortedIndex < sortedEntries.length - 1
                            ? sortedEntries[sortedIndex + 1]!.point.x
                            : 1;
                        const min = lineMinimum(currentLine);
                        const max = lineMaximum(currentLine);
                        return (
                          <tr key={entry.index} className="border-b border-app-border/30">
                            <td className="p-0">
                              <CommitNumberInput
                                aria-label={`Point ${entry.index + 1} X`}
                                step={0.001}
                                className={cn(
                                  'w-full border-0 bg-transparent px-2 py-1 text-role-body text-app-text-strong outline-none',
                                  xReadOnly
                                    ? 'cursor-default text-app-text-muted'
                                    : 'focus:bg-app-surface-raised focus:ring-1 focus:ring-inset focus:ring-app-accent',
                                )}
                                value={entry.point.x}
                                readOnly={xReadOnly}
                                resolveValue={(text) => {
                                  const parsed = Number.parseFloat(text);
                                  if (!Number.isFinite(parsed)) return entry.point.x;
                                  return clamp(parsed, prevX, nextX);
                                }}
                                onChange={(val) => commitCell(sortedIndex, 'x', val)}
                              />
                            </td>
                            <td className="p-0">
                              <CommitNumberInput
                                aria-label={`Point ${entry.index + 1} Y`}
                                step={0.001}
                                className="w-full border-0 bg-transparent px-2 py-1 text-role-body text-app-text-strong outline-none focus:bg-app-surface-raised focus:ring-1 focus:ring-inset focus:ring-app-accent"
                                value={entry.point.y}
                                readOnly={locked}
                                resolveValue={(text) => {
                                  const parsed = Number.parseFloat(text);
                                  if (!Number.isFinite(parsed) || parsed < min || parsed > max) {
                                    return null;
                                  }
                                  return parsed;
                                }}
                                onChange={(val) => commitCell(sortedIndex, 'y', val)}
                              />
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
                <div className="flex justify-end border-t border-app-border px-4 py-2">
                  <button
                    type="button"
                    className="rounded border border-app-border bg-app-surface px-4 py-1.5 text-role-body text-app-text-soft hover:border-app-accent"
                    onClick={closeEditor}
                  >
                    Close
                  </button>
                </div>
              </div>
            </div>
          );
        })()}
    </>
  );
}
