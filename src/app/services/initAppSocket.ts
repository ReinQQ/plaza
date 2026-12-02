import Echo from 'laravel-echo';
import Pusher from 'pusher-js';
import { io } from 'socket.io-client';
import api from '@app/api/index.ts';
import { useNowPlayingStatus } from '@app/composables/player/useNowPlayingStatus';
import { useSocketStore } from '@app/composables/useSocketStore.ts';
import type { StatusResource } from '@app/types';

let isInitialized = false;

export function initAppSocket(): void {
  if (isInitialized) return;
  isInitialized = true;

  const { setStatus, song, position, updatedAt, listeners, reactions } = useNowPlayingStatus();
  const { isConnected, isDead } = useSocketStore();

  const fetchStatusSnapshot = async (): Promise<void> => {
    try {
      const status = await api.get<StatusResource>('v2/status');
      if (status && status.song?.id) {
        setStatus(status);
      }
    } catch {
      // Keep current state when offline
    }
  };

  // Populate track metadata immediately before WebSocket handshake settles
  void fetchStatusSnapshot();

  const reverbAppId = import.meta.env.VITE_REVERB_APP_ID;
  if (reverbAppId) {
    const echo = new Echo({
      broadcaster: 'reverb',
      Pusher,
      key: reverbAppId,
      wsHost: 'plaza.one',
      wsPort: 80,
      wssPort: 443,
      forceTLS: true,
      enabledTransports: ['ws', 'wss'],
      wsPath: '/echo',
      disableStats: true,
      withoutInterceptors: true,
    });

    echo.connector.onConnectionChange(status => {
      isConnected.value = status === 'connected';
      if (status === 'failed') {
        isDead.value = true;
      }
    });

    echo
      .channel('status')
      .listen('.status', (data: StatusResource) => setStatus(data))
      .listen('.listeners', (data: { listeners: number }) => {
        listeners.value = data.listeners;
      })
      .listen('.reactions', (data: { reactions: number }) => {
        reactions.value = data.reactions;
      });
  } else {
    const socket = io('https://plaza.one', {
      path: '/ws',
      autoConnect: true,
      timeout: 5000,
      withCredentials: false,
    });

    socket.on('connect', () => {
      isConnected.value = true;
      isDead.value = false;
    });

    socket.on('disconnect', () => {
      isConnected.value = false;
    });

    socket.on('status', (data: StatusResource) => {
      setStatus(data);
    });

    socket.on('listeners', (count: number) => {
      listeners.value = count;
    });

    socket.on('reactions', (count: number) => {
      reactions.value = count;
    });

    socket.io.on('reconnect_failed', () => {
      isDead.value = true;
    });
  }

  let lastTrackBoundaryFetch = '';
  window.setInterval(() => {
    if (!isConnected.value) {
      void fetchStatusSnapshot();
      return;
    }

    if (song.length > 0 && updatedAt.value > 0) {
      const elapsed = Math.floor(Date.now() / 1000 - updatedAt.value) + position.value;
      if (elapsed >= song.length + 2 && lastTrackBoundaryFetch !== song.id) {
        lastTrackBoundaryFetch = song.id;
        void fetchStatusSnapshot();
      }
    }
  }, 5000);
}
