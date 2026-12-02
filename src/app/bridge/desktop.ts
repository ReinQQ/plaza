import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import {
  currentMonitor,
  getCurrentWindow,
  LogicalPosition,
  LogicalSize,
} from '@tauri-apps/api/window';
import { openUrl } from '@tauri-apps/plugin-opener';

export interface MediaSyncPayload {
  songId: string;
  artist: string;
  title: string;
  album: string;
  artworkUrl: string;
  lengthSecs: number;
  positionSecs: number;
  isPlaying: boolean;
}

export interface ApiProxyRequest {
  method: string;
  path: string;
  query?: [string, string][];
  body?: unknown;
  bearerToken?: string | null;
}

export interface ApiProxyResponse {
  status: number;
  data: unknown;
}

export type MediaCommand = 'play' | 'pause' | 'toggle' | 'stop';

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export async function invokeApiProxy(request: ApiProxyRequest): Promise<ApiProxyResponse> {
  return invoke<ApiProxyResponse>('api_request', { request });
}

export async function syncMediaState(payload: MediaSyncPayload): Promise<void> {
  if (!isTauri()) return;
  try {
    await invoke('update_media_state', { payload });
  } catch {
    // Ignore transient IPC errors during startup or shutdown
  }
}

export async function minimizeNativeWindow(): Promise<void> {
  if (!isTauri()) return;
  await getCurrentWindow().minimize();
}

export async function hideToTray(): Promise<void> {
  if (!isTauri()) return;
  await invoke('minimize_to_tray');
}

export async function listenMediaCommands(
  handler: (command: MediaCommand) => void,
): Promise<UnlistenFn> {
  if (!isTauri()) {
    return () => {};
  }
  return listen<MediaCommand>('media:command', event => {
    handler(event.payload);
  });
}

export async function openExternalUrl(url: string): Promise<void> {
  if (!isTauri()) {
    window.open(url, '_blank', 'noopener,noreferrer');
    return;
  }
  await openUrl(url);
}

export async function resizeDesktopWindow(targetWidth: number, targetHeight: number): Promise<void> {
  if (!isTauri()) return;

  const win = getCurrentWindow();
  const monitor = await currentMonitor();

  let clampedWidth = Math.max(240, Math.round(targetWidth));
  let clampedHeight = Math.max(120, Math.round(targetHeight));

  if (monitor) {
    const scale = monitor.scaleFactor || 1;
    const workArea = monitor.workArea;
    const maxW = Math.max(320, Math.floor(workArea.size.width / scale) - 24);
    const maxH = Math.max(240, Math.floor(workArea.size.height / scale) - 24);
    clampedWidth = Math.min(clampedWidth, maxW);
    clampedHeight = Math.min(clampedHeight, maxH);

    const pos = await win.outerPosition();
    const logicalX = Math.round(pos.x / scale);
    const logicalY = Math.round(pos.y / scale);
    const minX = Math.round(workArea.position.x / scale);
    const minY = Math.round(workArea.position.y / scale);
    const maxX = minX + Math.floor(workArea.size.width / scale) - clampedWidth;
    const maxY = minY + Math.floor(workArea.size.height / scale) - clampedHeight;

    const nextX = Math.max(minX, Math.min(logicalX, maxX));
    const nextY = Math.max(minY, Math.min(logicalY, maxY));

    await win.setSize(new LogicalSize(clampedWidth, clampedHeight));
    if (nextX !== logicalX || nextY !== logicalY) {
      await win.setPosition(new LogicalPosition(nextX, nextY));
    }
    return;
  }

  await win.setSize(new LogicalSize(clampedWidth, clampedHeight));
}
