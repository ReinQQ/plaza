<template>
  <div class="row gx-0">
    <div class="col-auto align-self-center">
      <div
        class="cover simple-border ratio ratio-1x1"
        :style="{ 'background-image': `url('${artwork}')` }"
        @click="openSongInfo"
      />
    </div>

    <div class="col" style="min-width: 0">
      <div class="player-meta ps-2 is-selectable">
        <div class="player-artist track-artist mb-2" :title="song.artist">
          {{ song.artist }}
        </div>
        <div class="player-title track-title" :title="song.title">
          {{ song.title }}
        </div>

        <div class="row my-2 py-1 gx-0">
          <div class="col-7 pe-2">
            <div class="text-field p-0 m-0 player-time-container">
              <canvas ref="canvas" class="player-visual" />
              <win-player-time ref="time" @stop-by-timer="stopAudio" />
            </div>
          </div>

          <div class="col-5 position-relative">
            <win-player-volume :volume="volume" @update-volume="setVolume" />
          </div>
        </div>

        <div class="row gx-1">
          <div class="col-7 pe-2">
            <div class="row gx-1">
              <div :class="{ 'col-7': !isPlaying, 'col-5': isPlaying }">
                <win-button class="w-100 player-play" @click="play()">
                  {{ playText }}
                </win-button>
              </div>
              <div v-if="isPlaying" class="col-3">
                <win-button class="w-100" @click="openTimerWindow">
                  <i :style="{ color: timerColor }" class="i icon-clock" />
                </win-button>
              </div>
              <div :class="{ 'col-5': !isPlaying, 'col-4': isPlaying }">
                <win-player-reactions />
              </div>
            </div>
          </div>

          <div class="col-5">
            <div class="row gx-1">
              <div class="col-6">
                <win-button class="w-100" icon="person" @click="openWindow(Win.USER)" />
              </div>
              <div class="col-6">
                <win-button class="w-100" icon="gears" @click="openWindow(Win.SETTINGS)" />
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
  import { computed, onMounted, ref, watch } from 'vue';
  import { useI18n } from 'vue-i18n';
  import type WinPlayerTime from '@app/components/player/WinPlayerTime.vue';
  import { PlayerState } from '@app/types/types.ts';
  import { useVolumeControl } from '@app/composables/player/useVolumeControl.ts';
  import { useAudioPlayer } from '@app/composables/player/useAudioPlayer.ts';
  import { useWindows } from '@app/composables/useWindows.ts';
  import { useWindowDialogs } from '@app/composables/useWindowDialogs.ts';
  import { useNowPlayingStatus } from '@app/composables/player/useNowPlayingStatus.ts';
  import { Win } from '@app/types';
  import { usePlayerPlayback } from '@app/composables/player/usePlayerPlayback.ts';
  import { useSleepTimer } from '@app/composables/useSleepTimer.ts';

  const { volume } = useVolumeControl();
  const { playAudio, stopAudio, setVisualCanvas } = useAudioPlayer();
  const { song } = useNowPlayingStatus();

  const { t } = useI18n();
  const { openWindow } = useWindows();
  const { showSongInfo } = useWindowDialogs();
  const { state } = usePlayerPlayback();
  const { sleepTime } = useSleepTimer();

  const time = ref<InstanceType<typeof WinPlayerTime>>();
  const canvas = ref<InstanceType<typeof HTMLCanvasElement>>();

  const artwork = computed(() => {
    return song.artwork_src || 'https://i.plaza.one/artwork_dead.jpg';
  });

  const playText = computed((): string => {
    switch (state.value) {
      case PlayerState.LOADING:
        return t('loading');
      case PlayerState.PLAYING:
        return t('win.player.btn_stop');
      default:
        return t('win.player.btn_play');
    }
  });

  const isPlaying = computed(() => state.value === PlayerState.PLAYING);
  const timerColor = computed(() => (sleepTime.value > 0 ? '#3455DB' : ''));

  function setVolume(vol: number) {
    volume.value = vol;
  }

  function play(): void {
    if (state.value === PlayerState.IDLE) {
      playAudio();
    } else {
      stopAudio();
    }
  }

  function openSongInfo(): void {
    if (song.id) {
      showSongInfo(song.id);
    }
  }

  function openTimerWindow(): void {
    openWindow(Win.PLAYER_TIMER);
  }

  onMounted(() => {
    if (canvas.value) {
      setVisualCanvas(canvas.value);
    }

    watch(volume, newVolume => {
      time.value?.showText(t('win.player.volume', { volume: newVolume }));
    });
  });
</script>
