import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { TimeConversionContext } from '../../../../../shared/project-editor';
import {
  COMPACT_TIME_BASE_OPTIONS,
  TIME_BASE_OPTIONS,
  WALLCLOCK_TIME_BASES,
  formatForBase,
  parseForBase,
  parseWallClockSeconds,
} from '../../../../time/time-unit-logic';
import {
  BLUE_INSPECTOR_INPUT_CLASS,
  BLUE_INSPECTOR_TIME_BASE_SELECT_CLASS,
} from '../shared/compactFieldStyles';
import { AppSelect } from '../../../AppSelect';
import { useProjectInputSettlement } from '../../../../hooks/use-project-input-settlement';
import { cn } from '../../../../lib/cn';

export type { TimeConversionContext };

interface TimeUnitEditorProps {
  valueBeats: number;
  timeBase: string;
  timeContext: TimeConversionContext;
  durationMode: boolean;
  disabled?: boolean;
  layout?: 'stacked' | 'inline';
  allowedTimeBases?: readonly string[];
  localBaseOnly?: boolean;
  referenceStartBeats?: number;
  exactDurationSeconds?: number;
  onCommitSeconds?: (seconds: number) => string | void;
  settleProjectEdit?: boolean;
  inputId?: string;
  ariaLabel?: string;
  onCommit: (beats: number, timeBase: string) => string | void;
}

export default function TimeUnitEditor({
  valueBeats,
  timeBase,
  timeContext,
  durationMode,
  disabled,
  layout = 'stacked',
  allowedTimeBases,
  localBaseOnly = false,
  referenceStartBeats,
  exactDurationSeconds,
  onCommitSeconds,
  settleProjectEdit = false,
  inputId,
  ariaLabel,
  onCommit,
}: TimeUnitEditorProps): React.ReactElement {
  const resolveBase = useCallback(
    (candidate: string) => {
      if (!allowedTimeBases || allowedTimeBases.length === 0) return candidate;
      return allowedTimeBases.includes(candidate) ? candidate : allowedTimeBases[0]!;
    },
    [allowedTimeBases],
  );

  const [activeBase, setActiveBase] = useState(() => resolveBase(timeBase));
  const formatOpts = useMemo(
    () => ({ referenceStartBeats, exactDurationSeconds }),
    [referenceStartBeats, exactDurationSeconds],
  );

  const [draft, setDraft] = useState(() =>
    formatForBase(valueBeats, resolveBase(timeBase), timeContext, durationMode, formatOpts),
  );
  const [error, setError] = useState<string | null>(null);
  const lastCommitted = useRef(valueBeats);
  const lastCommittedSeconds = useRef(exactDurationSeconds);
  const inputRef = useRef<HTMLInputElement>(null);
  const draftDirty = useRef(false);
  const errorId = React.useId();

  useEffect(() => {
    const resolved = resolveBase(localBaseOnly ? activeBase : timeBase);
    if (resolved !== activeBase) {
      setActiveBase(resolved);
    }
  }, [timeBase, activeBase, localBaseOnly, resolveBase]);

  const canonicalText = formatForBase(
    valueBeats,
    activeBase,
    timeContext,
    durationMode,
    formatOpts,
  );
  useLayoutEffect(() => {
    setDraft(canonicalText);
    lastCommitted.current = valueBeats;
    lastCommittedSeconds.current = exactDurationSeconds;
    draftDirty.current = false;
    setError(null);
  }, [canonicalText, valueBeats, activeBase, exactDurationSeconds]);

  useEffect(() => {
    if (!localBaseOnly && timeBase !== activeBase) {
      setActiveBase(resolveBase(timeBase));
    }
  }, [timeBase, activeBase, localBaseOnly, resolveBase]);

  const commitText = useCallback(() => {
    if (!draftDirty.current) return;
    if (
      draft ===
      formatForBase(lastCommitted.current, activeBase, timeContext, durationMode, formatOpts)
    ) {
      draftDirty.current = false;
      setError(null);
      return;
    }
    if (onCommitSeconds && (WALLCLOCK_TIME_BASES as readonly string[]).includes(activeBase)) {
      const secs = parseWallClockSeconds(draft, activeBase, timeContext);
      if (secs === null || secs <= 0) {
        setError('Enter a valid positive duration for the selected format.');
        return;
      }
      if (
        lastCommittedSeconds.current === undefined ||
        Math.abs(secs - lastCommittedSeconds.current) > 1e-10
      ) {
        const rejection = onCommitSeconds(secs);
        if (typeof rejection === 'string' && rejection.length > 0) {
          setError(rejection);
          return;
        }
        lastCommittedSeconds.current = secs;
      }
      draftDirty.current = false;
      setError(null);
      setDraft(
        formatForBase(valueBeats, activeBase, timeContext, durationMode, {
          ...formatOpts,
          exactDurationSeconds: secs,
        }),
      );
      return;
    }

    const parsed = parseForBase(draft, activeBase, timeContext, durationMode, formatOpts);
    if (parsed === null) {
      setError('Enter a valid time for the selected format and counting mode.');
      return;
    }
    if (Math.abs(parsed - lastCommitted.current) > 1e-10) {
      const rejection = onCommit(parsed, activeBase);
      if (typeof rejection === 'string' && rejection.length > 0) {
        setError(rejection);
        return;
      }
      lastCommitted.current = parsed;
    }
    draftDirty.current = false;
    setError(null);
    setDraft(formatForBase(parsed, activeBase, timeContext, durationMode, formatOpts));
  }, [
    draft,
    activeBase,
    timeContext,
    durationMode,
    formatOpts,
    onCommitSeconds,
    valueBeats,
    onCommit,
  ]);

  useProjectInputSettlement(inputRef, commitText, settleProjectEdit && !disabled);

  const handleBaseChange = useCallback(
    (newBase: string) => {
      if (parseForBase(draft, activeBase, timeContext, durationMode, formatOpts) === null) {
        setError('Enter a valid time before changing format.');
        return;
      }
      const currentBeats = lastCommitted.current;
      draftDirty.current = false;
      setError(null);
      setDraft(formatForBase(currentBeats, newBase, timeContext, durationMode, formatOpts));
      setActiveBase(newBase);
      if (!localBaseOnly && newBase !== timeBase) {
        lastCommitted.current = currentBeats;
        onCommit(currentBeats, newBase);
      }
    },
    [draft, activeBase, timeBase, timeContext, durationMode, formatOpts, localBaseOnly, onCommit],
  );

  const selectOptions = useMemo(() => {
    const baseList = layout === 'inline' ? COMPACT_TIME_BASE_OPTIONS : TIME_BASE_OPTIONS;
    if (!allowedTimeBases || allowedTimeBases.length === 0) return baseList;
    return baseList.filter((opt) => allowedTimeBases.includes(opt.value));
  }, [layout, allowedTimeBases]);

  const inputElement = (
    <input
      ref={inputRef}
      id={inputId}
      aria-label={ariaLabel}
      type="text"
      className={cn(BLUE_INSPECTOR_INPUT_CLASS, layout === 'inline' && 'min-w-0 flex-1')}
      value={draft}
      data-history-scope={settleProjectEdit ? 'project' : undefined}
      aria-invalid={error !== null}
      aria-describedby={error ? errorId : undefined}
      disabled={disabled}
      onChange={(e) => {
        draftDirty.current = true;
        setError(null);
        setDraft(e.target.value);
      }}
      onBlur={commitText}
      onKeyDown={(e) => {
        if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
          e.preventDefault();
          commitText();
        }
        if (e.key === 'Escape') {
          e.preventDefault();
          draftDirty.current = false;
          setError(null);
          setDraft(
            formatForBase(lastCommitted.current, activeBase, timeContext, durationMode, formatOpts),
          );
        }
      }}
    />
  );

  const selectElement = (
    <AppSelect
      aria-label={ariaLabel ? `${ariaLabel} format` : undefined}
      className={
        layout === 'inline'
          ? 'w-[74px] shrink-0 rounded border border-blue-border bg-blue-bg px-1.5 py-1 text-role-body text-gray-300 focus:border-blue-accent focus:outline-none'
          : BLUE_INSPECTOR_TIME_BASE_SELECT_CLASS
      }
      value={activeBase}
      disabled={disabled}
      onValueChange={handleBaseChange}
      options={selectOptions}
    />
  );

  return (
    <div className="flex flex-col gap-0.5">
      {layout === 'inline' ? (
        <div className="flex items-center gap-1">
          {inputElement}
          {selectElement}
        </div>
      ) : (
        <>
          {selectElement}
          {inputElement}
        </>
      )}
      {error && (
        <span id={errorId} role="alert" className="text-role-callout text-red-400">
          {error}
        </span>
      )}
    </div>
  );
}
