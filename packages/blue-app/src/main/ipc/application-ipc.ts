import { AUDIO_CLIP_DROP_CHANNEL, IMPORT_AUDIO_CLIP_CHANNEL } from '../../shared/file-manager';
import {
  MCP_SERVER_COPY_CLIENT_CONFIG_CHANNEL,
  MCP_SERVER_COPY_CREDENTIAL_CHANNEL,
  MCP_SERVER_GET_STATUS_CHANNEL,
  MCP_SERVER_ROTATE_CREDENTIAL_CHANNEL,
} from '../../shared/mcp-server';
import {
  registerIpcTransaction,
  type IpcMainEventListener,
  type IpcMainInvokeHandler,
  type IpcMainLike,
} from './ipc-registration';

export const APPLICATION_IPC_CHANNELS = [
  'blue:native-confirmation:show',
  'clipboard:read-text',
  'clipboard:write-text',
  'settings:confirm-close',
  'settings:close-response',
  'settings:open',
  'app-metadata:get',
  'about:close',
  'program-settings:get',
  'program-settings:save',
  'engine-runtime:probe',
  'engine-runtime:query-csound-io',
  'program-settings:reset-panel',
  'osc-control:get-snapshot',
  MCP_SERVER_GET_STATUS_CHANNEL,
  MCP_SERVER_COPY_CREDENTIAL_CHANNEL,
  MCP_SERVER_COPY_CLIENT_CONFIG_CHANNEL,
  MCP_SERVER_ROTATE_CREDENTIAL_CHANNEL,
  'program-settings:usage-matrix',
  'program-settings:sync-legacy-renderer-settings',
  'program-settings:update-playback-preferences',
  'file-manager:get-roots',
  'file-manager:list-directory',
  'file-manager:validate-directory',
  'commit-audio-file-drop',
  AUDIO_CLIP_DROP_CHANNEL,
  IMPORT_AUDIO_CLIP_CHANNEL,
  'window-layout:get',
  'window-layout:get-display-work-areas',
  'window-layout:update',
  'window-layout:reset',
  'csound-manual:open',
] as const;

export type ApplicationIpcChannel = (typeof APPLICATION_IPC_CHANNELS)[number];
export const APPLICATION_LISTENERS = ['settings:close-response', AUDIO_CLIP_DROP_CHANNEL] as const;
export type ApplicationListenerChannel = (typeof APPLICATION_LISTENERS)[number];

export function isApplicationListener(
  channel: ApplicationIpcChannel,
): channel is ApplicationListenerChannel {
  return APPLICATION_LISTENERS.some((listener) => listener === channel);
}

export interface ApplicationIpcOptions {
  readonly ipcMain: IpcMainLike;
  readonly handlers: Readonly<
    Record<Exclude<ApplicationIpcChannel, ApplicationListenerChannel>, IpcMainInvokeHandler>
  >;
  readonly listeners: Readonly<Record<ApplicationListenerChannel, IpcMainEventListener>>;
}

export function registerApplicationIpc(options: ApplicationIpcOptions): () => void {
  return registerIpcTransaction(options.ipcMain, 'application', (scope) => {
    for (const channel of APPLICATION_IPC_CHANNELS) {
      if (isApplicationListener(channel)) {
        scope.on(channel, options.listeners[channel]);
      } else {
        scope.handle(channel, options.handlers[channel]);
      }
    }
  });
}
