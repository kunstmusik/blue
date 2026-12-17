import React, { useCallback } from 'react';
import { useBsbValueDrag } from './useBsbValueDrag';
import {
  BSB_VALUE_PANEL_HEIGHT,
  BSB_VALUE_PANEL_WIDTH,
} from '../../../../../../../shared/bsb-widget-layout';
import WidgetWrapper from './WidgetWrapper';
import { ValuePanel, formatDisplayValue, formatValue } from './ValuePanel';
import {
  computeKeyboardSteppedValue,
  getWidgetDisplaySize,
  getWidgetResolution,
  getWidgetResolutionDecimal,
  snapWidgetValueToResolution,
} from './utils';
import type { BSBWidgetPatchComponentProps } from './widget-component-props';

type BSBHSliderWidgetProps = BSBWidgetPatchComponentProps;

const TRACK_H = 4;
const THUMB_R = 7;

function BSBHSliderWidget({
  node,
  isSelected,
  editEnabled,
  onWidgetSelect,
  onBsbInterfacePatch,
  resizeMeta,
  gridSnapEnabled,
  gridSnapWidth,
  gridSnapHeight,
  selectedWidgetIds,
  getWidgetPosition,
  onWidgetAction,
}: BSBHSliderWidgetProps): React.ReactElement {
  const sliderWidth =
    typeof node.properties.sliderWidth === 'number' ? node.properties.sliderWidth : 150;
  const displaySize = getWidgetDisplaySize(node);
  const value = node.value;
  const minimum = node.minimum;
  const maximum = node.maximum;
  const showValue = node.properties.valueDisplayEnabled === true;
  const resolution = getWidgetResolution(node);
  const resolutionDecimal = getWidgetResolutionDecimal(node);

  const totalWidth = displaySize.width;
  const totalHeight = displaySize.height;
  const range = maximum - minimum || 1;
  const pct = Math.max(0, Math.min(1, (value - minimum) / range));

  const strVal = formatValue(value);
  const displayVal = formatDisplayValue(strVal);

  const handleMouseDown = useBsbValueDrag(node, editEnabled, (rect, event) => {
    const position = event.clientX - rect.left;
    const pct = Math.max(0, Math.min(1, (position - THUMB_R) / (sliderWidth - 2 * THUMB_R)));
    const rawValue = minimum + pct * range;
    onBsbInterfacePatch({
      type: 'updateWidgetProperties',
      widgetId: node.id,
      properties: {
        value: snapWidgetValueToResolution(
          rawValue,
          minimum,
          maximum,
          resolution,
          resolutionDecimal,
        ),
      },
    });
  });

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<SVGSVGElement>) => {
      if (editEnabled) return;
      const nextVal = computeKeyboardSteppedValue({
        current: value,
        min: minimum,
        max: maximum,
        resolution,
        resolutionDecimal,
        key: e.key,
        shiftKey: e.shiftKey,
        axis: 'horizontal',
      });
      if (nextVal !== null) {
        e.preventDefault();
        e.stopPropagation();
        onBsbInterfacePatch({
          type: 'updateWidgetProperties',
          widgetId: node.id,
          properties: { value: nextVal },
        });
      }
    },
    [
      onBsbInterfacePatch,
      editEnabled,
      value,
      minimum,
      maximum,
      resolution,
      resolutionDecimal,
      node.id,
    ],
  );

  return (
    <WidgetWrapper
      node={node}
      isSelected={isSelected}
      editEnabled={editEnabled}
      onWidgetSelect={onWidgetSelect}
      displayWidth={displaySize.width}
      displayHeight={displaySize.height}
      resizeMeta={resizeMeta}
      gridSnapEnabled={gridSnapEnabled}
      gridSnapWidth={gridSnapWidth}
      gridSnapHeight={gridSnapHeight}
      onBsbInterfacePatch={onBsbInterfacePatch}
      selectedWidgetIds={selectedWidgetIds}
      getWidgetPosition={getWidgetPosition}
      onWidgetAction={onWidgetAction}
    >
      <div className="flex h-full w-full" style={{ width: totalWidth, height: totalHeight }}>
        <svg
          width={sliderWidth}
          height={totalHeight}
          className="block focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-app-focus rounded-sm"
          style={{ cursor: editEnabled ? 'default' : 'pointer' }}
          onMouseDown={handleMouseDown}
          onKeyDown={handleKeyDown}
          tabIndex={editEnabled ? -1 : 0}
          role="slider"
          aria-orientation="horizontal"
          aria-label={node.objectName || 'Horizontal Slider'}
          aria-valuemin={minimum}
          aria-valuemax={maximum}
          aria-valuenow={value}
          aria-valuetext={showValue ? strVal : String(value)}
        >
          <rect
            x={THUMB_R}
            y={totalHeight / 2 - TRACK_H / 2}
            width={sliderWidth - 2 * THUMB_R}
            height={TRACK_H}
            rx={2}
            ry={2}
            fill="rgb(63,102,150)"
          />
          <rect
            x={THUMB_R}
            y={totalHeight / 2 - TRACK_H / 2}
            width={(sliderWidth - 2 * THUMB_R) * pct}
            height={TRACK_H}
            rx={2}
            ry={2}
            fill="rgb(102,177,253)"
          />
          <circle
            cx={THUMB_R + (sliderWidth - 2 * THUMB_R) * pct}
            cy={totalHeight / 2}
            r={THUMB_R}
            fill="rgb(102,177,253)"
          />
          <circle
            cx={THUMB_R + (sliderWidth - 2 * THUMB_R) * pct}
            cy={totalHeight / 2}
            r={THUMB_R - 2}
            fill="rgb(38,51,76)"
          />
        </svg>
        {showValue && (
          <ValuePanel
            value={displayVal}
            fullValue={strVal}
            width={BSB_VALUE_PANEL_WIDTH}
            height={BSB_VALUE_PANEL_HEIGHT}
            onCommit={(v) => {
              const parsed = parseFloat(v);
              if (!isNaN(parsed)) {
                const clamped = Math.max(minimum, Math.min(maximum, parsed));
                const snapped = snapWidgetValueToResolution(
                  clamped,
                  minimum,
                  maximum,
                  resolution,
                  resolutionDecimal,
                );
                onBsbInterfacePatch({
                  type: 'updateWidgetProperties',
                  widgetId: node.id,
                  properties: { value: snapped },
                });
              }
            }}
          />
        )}
      </div>
    </WidgetWrapper>
  );
}

export default React.memo(BSBHSliderWidget);
