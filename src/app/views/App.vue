<template>
  <div
    class="app-desktop"
    :class="themeName"
    :data-theme="themeName"
    :data-tauri-drag-region="isDesktop ? '' : undefined"
    :style="isCompactMode && isDesktop ? { backgroundColor } : { backgroundImage, backgroundColor }"
  >
    <router-view />
    <win-window
      v-for="window in openedWindows"
      :id="window.id"
      :key="window.id"
      :component="window.component"
    />
    <win-taskbar v-if="!isCompactMode || !isDesktop" />
  </div>
</template>

<script setup lang="ts">
  import { nextTick, onMounted, onUnmounted, watch } from 'vue';
  import { useI18n } from 'vue-i18n';
  import { useRouter } from 'vue-router';
  import { useEventListener } from '@vueuse/core';
  import type { UnlistenFn } from '@tauri-apps/api/event';
  import { Win } from '@app/types';
  import { useWindows } from '@app/composables/useWindows.ts';
  import { useAppSettings } from '@app/composables/useAppSettings.ts';
  import { useBackgrounds } from '@app/composables/useBackgrounds.ts';
  import { useThemeColor } from '@app/composables/useThemeColor.ts';
  import { useAudioPlayer } from '@app/composables/player/useAudioPlayer.ts';
  import {
    isTauri,
    listenMediaCommands,
    openExternalUrl,
    resizeDesktopWindow,
  } from '@app/bridge/desktop.ts';

  const i18n = useI18n();
  const router = useRouter();
  const { openedWindows, isCompactMode } = useWindows();
  const { themeName, language } = useAppSettings();
  const { playAudio, stopAudio, toggleAudio } = useAudioPlayer();
  const { backgroundImage, backgroundColor, initBackground } = useBackgrounds();

  const isDesktop = isTauri();
  let unlistenMedia: UnlistenFn | null = null;

  useThemeColor();
  void initBackground();

  watch(
    () => language.value,
    () => {
      i18n.locale.value = language.value;
    },
  );

  watch(
    () => openedWindows.value,
    n => {
      if (Object.keys(n).length === 0) {
        void router.push({ name: 'index' });
      }
    },
    { deep: true },
  );

  watch(
    () => Object.keys(openedWindows.value).join(','),
    async () => {
      if (!isDesktop) return;
      await nextTick();

      if (isCompactMode.value) {
        const playerEl = document.getElementById('window-' + Win.PLAYER);
        if (playerEl) {
          await resizeDesktopWindow(454, Math.ceil(playerEl.offsetHeight));
        } else {
          await resizeDesktopWindow(454, 222);
        }
        return;
      }

      const openList = Object.values(openedWindows.value);
      const maxWidth = Math.max(540, ...openList.map(w => w.width + 48));
      const maxHeight = Math.max(480, ...openList.map(w => (w.height ?? 400) + 84));
      await resizeDesktopWindow(maxWidth, maxHeight);
      window.dispatchEvent(new Event('resize'));
    },
  );

  useEventListener(document, 'click', (e: MouseEvent) => {
    const target = e.target as HTMLElement | null;
    const anchor = target?.closest('a');
    if (!anchor) return;
    const href = anchor.getAttribute('href');
    if (href && /^(https?:|mailto:)/i.test(href)) {
      e.preventDefault();
      void openExternalUrl(href);
    }
  });

  onMounted(async () => {
    i18n.locale.value = language.value;
    if (isDesktop) {
      unlistenMedia = await listenMediaCommands(cmd => {
        if (cmd === 'play') playAudio();
        else if (cmd === 'pause' || cmd === 'stop') stopAudio();
        else if (cmd === 'toggle') toggleAudio();
      });
    }
  });

  onUnmounted(() => {
    unlistenMedia?.();
    unlistenMedia = null;
  });
</script>
