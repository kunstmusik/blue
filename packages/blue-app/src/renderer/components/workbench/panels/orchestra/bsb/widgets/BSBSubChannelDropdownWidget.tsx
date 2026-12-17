import React from 'react';
import { Channel } from '@blue/data';
import { AppSelect } from '../../../../../AppSelect';
import { useProjectStore } from '../../../../../../stores/project-store';
import { dispatchBsbAction } from '../bsb-history';
import { getWidgetDisplaySize, stripBsbSwingHtmlText } from './utils';
import BsbTextLabel from './BsbTextLabel';
import WidgetWrapper from './WidgetWrapper';
import type { BSBWidgetComponentProps } from './widget-component-props';

type BSBSubChannelDropdownWidgetProps = BSBWidgetComponentProps;

function BSBSubChannelDropdownWidget({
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
}: BSBSubChannelDropdownWidgetProps): React.ReactElement {
  const subChannels = useProjectStore((state) => state.mixer?.subChannels);
  const selected =
    typeof node.properties.channelOutput === 'string' && node.properties.channelOutput
      ? node.properties.channelOutput
      : Channel.MASTER;
  const available = new Set([
    Channel.MASTER,
    ...(subChannels ?? []).map((channel) => channel.name),
  ]);
  const values = available.has(selected) ? [...available] : [...available, selected];
  const options = values.map((value) => ({
    value,
    textValue: stripBsbSwingHtmlText(value),
    label: (
      <BsbTextLabel text={value} plainClassName="block truncate" htmlClassName="block max-w-full" />
    ),
    disabled: !available.has(value),
  }));
  const displaySize = getWidgetDisplaySize(node);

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
      <AppSelect
        aria-label={
          node.objectName ? 'Subchannel output for ' + node.objectName : 'Subchannel output'
        }
        title={stripBsbSwingHtmlText(selected)}
        value={selected}
        options={options}
        className="h-full w-full border-blue-border bg-app-bsb-control"
        tabIndex={editEnabled ? -1 : undefined}
        style={{ pointerEvents: editEnabled ? 'none' : undefined }}
        onKeyDown={(event) => {
          if (editEnabled) event.preventDefault();
        }}
        onValueChange={(channelOutput) => {
          if (editEnabled || !onBsbInterfacePatch || channelOutput === selected) return;
          dispatchBsbAction(
            onBsbInterfacePatch,
            [{ type: 'updateWidgetProperties', widgetId: node.id, properties: { channelOutput } }],
            'Change instrument subchannel output',
          );
        }}
      />
    </WidgetWrapper>
  );
}

export default React.memo(BSBSubChannelDropdownWidget);
