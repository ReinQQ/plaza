import Hls from 'hls.js';
import { watch } from 'vue';
import { isTauri, syncMediaState } from '@app/bridge/desktop.ts';
import { useVolumeControl } from '@app/composables/player/useVolumeControl.ts';
import { PlayerState } from '@app/types/types.ts';
import { useVisual } from '@app/composables/player/useVisual.ts';
import { useAppSettings } from '@app/composables/useAppSettings.ts';
import { useNowPlayingStatus } from '@app/composables/player/useNowPlayingStatus.ts';
import { usePlayerPlayback } from '@app/composables/player/usePlayerPlayback.ts';
import { useSleepTimer } from '@app/composables/useSleepTimer.ts';

let hls: Hls | null = null;
let audio: HTMLAudioElement | null = null;
let visualCanvas: HTMLCanvasElement | null = null;
let watchersRegistered = false;

function computeElapsedSeconds(updatedAt: number, basePosition: number, length: number): number {
  if (!updatedAt) return Math.max(0, basePosition);
  const elapsed = Math.floor(Date.now() / 1000 - updatedAt) + basePosition;
  if (elapsed < 0) return 0;
  if (length > 0 && elapsed > length) return length;
  return elapsed;
}

export function useAudioPlayer(): {
  playAudio: () => void;
  stopAudio: () => void;
  toggleAudio: () => void;
  setVisualCanvas: (canvas: HTMLCanvasElement) => void;
} {
  const { volume } = useVolumeControl();
  const { startVisual, stopVisual } = useVisual();
  const { useHls, lowQuality } = useAppSettings();
  const { song, position, updatedAt } = useNowPlayingStatus();
  const { state } = usePlayerPlayback();
  const { sleepTime } = useSleepTimer();

  const pushNativeMediaSync = (): void => {
    const isPlaying = state.value === PlayerState.PLAYING;
    const positionSecs = computeElapsedSeconds(updatedAt.value, position.value, song.length);

    if (isTauri()) {
      void syncMediaState({
        songId: song.id,
        artist: song.artist,
        title: song.title,
        album: song.album,
        artworkUrl: song.artwork_src ?? '',
        lengthSecs: Math.max(0, Math.floor(song.length || 0)),
        positionSecs: Math.max(0, Math.floor(positionSecs)),
        isPlaying,
      });
    } else if (isPlaying) {
      updateMediaSession();
      updateMediaSessionPosition();
    }
  };

  const updateAudioMetadata = (): void => {
    if (state.value === PlayerState.PLAYING && song.title) {
      document.title = `${song.artist} - ${song.title}`;
    } else {
      document.title = 'Nightwave Plaza - Online Vaporwave Radio';
    }
    pushNativeMediaSync();
  };

  if (!watchersRegistered) {
    watchersRegistered = true;

    watch(volume, newVolume => {
      if (audio) {
        audio.volume = newVolume / 100;
      }
    });

    watch(
      () => [song.id, song.title, song.artist, song.artwork_src, updatedAt.value],
      () => {
        updateAudioMetadata();
      },
    );

    watch(
      () => state.value,
      () => {
        updateAudioMetadata();
      },
    );
  }

  const setVisualCanvas = (canvas: HTMLCanvasElement): void => {
    visualCanvas = canvas;
  };

  const cleanupAudioNodes = (): void => {
    stopVisual();
    hls?.detachMedia();
    hls?.destroy();
    hls = null;

    if (audio) {
      audio.removeEventListener('play', onAudioPlayEvent);
      audio.removeEventListener('pause', onAudioPauseEvent);
      audio.pause();
      audio.src = '';
      audio.remove();
      audio = null;
    }
  };

  const playAudio = (): void => {
    if (audio || state.value === PlayerState.PLAYING) {
      cleanupAudioNodes();
    }

    state.value = PlayerState.LOADING;
    const currentAudio = document.createElement('audio');
    currentAudio.crossOrigin = 'anonymous';
    audio = currentAudio;

    if (Hls.isSupported() && useHls.value) {
      const currentHls = new Hls();
      hls = currentHls;
      currentHls.loadSource('https://radio.plaza.one/hls');
      currentHls.attachMedia(currentAudio);
      if (lowQuality.value) {
        currentHls.currentLevel = 0;
      }
      let recoveredMedia = false;
      currentHls.on(Hls.Events.ERROR, (_event, data) => {
        if (!data.fatal || hls !== currentHls) return;
        if (data.type === Hls.ErrorTypes.MEDIA_ERROR && !recoveredMedia) {
          recoveredMedia = true;
          currentHls.recoverMediaError();
          return;
        }
        stopAudio();
      });
    } else {
      const noCacheStr = 'nocache=' + Date.now();
      currentAudio.src = lowQuality.value
        ? 'https://radio.plaza.one/mp3_low?' + noCacheStr
        : 'https://radio.plaza.one/mp3?' + noCacheStr;
    }

    currentAudio.volume = volume.value / 100;
    currentAudio.addEventListener('play', onAudioPlayEvent);
    currentAudio.addEventListener('pause', onAudioPauseEvent);
    sleepTime.value = 0;

    currentAudio
      .play()
      .then(() => {
        // Ignore stale resolve if stopAudio() ran while stream was buffering
        if (audio !== currentAudio) {
          return;
        }
        state.value = PlayerState.PLAYING;
        setMediaSessionActions();
        updateAudioMetadata();

        if (visualCanvas) {
          startVisual(currentAudio, visualCanvas);
        }
      })
      .catch(() => {
        if (audio === currentAudio) {
          stopAudio();
        }
      });
  };

  const stopAudio = (): void => {
    setMediaSessionState('none');
    cleanupAudioNodes();
    state.value = PlayerState.IDLE;
    sleepTime.value = 0;
    updateAudioMetadata();
  };

  const toggleAudio = (): void => {
    if (state.value === PlayerState.IDLE) {
      playAudio();
    } else {
      stopAudio();
    }
  };

  function updateMediaSession(): void {
    if (!isTauri() && 'mediaSession' in navigator) {
      navigator.mediaSession.metadata = new MediaMetadata({
        title: song.title,
        artist: song.artist,
        album: song.album,
        artwork: [{ src: song.artwork_src ?? '', sizes: '500x500', type: 'image/jpg' }],
      });
    }
  }

  function onAudioPlayEvent(): void {
    setMediaSessionState('playing');
  }

  function onAudioPauseEvent(): void {
    setMediaSessionState('paused');
  }

  function setMediaSessionActions(): void {
    if (!isTauri() && 'mediaSession' in navigator) {
      try {
        navigator.mediaSession.setActionHandler('play', playAudio);
        navigator.mediaSession.setActionHandler('pause', stopAudio);
      } catch {
        // Ignore unsupported media session actions
      }
    }
  }

  function setMediaSessionState(playbackState: MediaSessionPlaybackState): void {
    if (!isTauri() && 'mediaSession' in navigator) {
      navigator.mediaSession.playbackState = playbackState;
    }
  }

  function updateMediaSessionPosition(): void {
    if (!isTauri() && 'mediaSession' in navigator && 'setPositionState' in navigator.mediaSession) {
      navigator.mediaSession.setPositionState({
        duration: song.length,
        position: position.value,
      });
    }
  }

  return { playAudio, stopAudio, toggleAudio, setVisualCanvas };
}
