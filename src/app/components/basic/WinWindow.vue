<template>
  <div
    v-show="!windowState.isMinimized"
    :id="'window-' + id"
    ref="windowRef"
    class="win-window"
    :style="style"
    :class="{ 'window-alert': windowState.isAlert, 'is-compact-shell': isCompactPlayer }"
    @mousedown="pullUp"
  >
    <div class="inner" :class="{ 'd-flex flex-column h-100': windowState.height }">
      <div
        class="win-window__header"
        :class="{ inactive: !isActive }"
        :data-tauri-drag-region="usesNativeWindowDrag ? '' : undefined"
        @pointerdown.stop="onHeaderPointerDown"
      >
        <img :src="windowIcon.src" :srcset="windowIcon.srcset" width="16" height="16" alt="icon" />
        {{ windowTitle }}
        <div
          v-if="windowState.headerButtons?.length !== 0"
          class="buttons"
          @pointerdown.stop
          @mousedown.stop
        >
          <win-button v-if="showMinimizeButton" class="button-minimize" @click="minimize">
            <span />
          </win-button>
          <win-button v-if="showMaximizeButton" class="button-maximize" @click="toggleFullScreen">
            <span />
          </win-button>
          <win-button v-if="showCloseButton" class="button-close" @click="close">
            <span />
          </win-button>
        </div>
      </div>

      <component :is="props.component" />
    </div>
  </div>
</template>

<script setup lang="ts">
  import {
    computed,
    type CSSProperties,
    onMounted,
    onUnmounted,
    provide,
    type Ref,
    ref,
    toRef,
    watch,
  } from 'vue';
  import { useWindows } from '@app/composables/useWindows.ts';
  import { useDraggableWindow } from '@app/composables/useDraggableWindow.ts';
  import { useI18n } from 'vue-i18n';
  import { Win, WindowHeaderButtons, type WindowState } from '@app/types';
  import { getWindowIcon } from '@app/utils/icons';
  import { useFullscreen } from '@app/composables/useFullscreen.ts';
  import { useEventListener } from '@vueuse/core';
  import {
    hideToTray,
    isTauri,
    minimizeNativeWindow,
    resizeDesktopWindow,
  } from '@app/bridge/desktop.ts';

  const emit = defineEmits(['closed']);
  const {
    openedWindows,
    activeWindow,
    isCompactMode,
    pullUp: pullUpWindow,
    minimizeWindow,
    closeWindow,
  } = useWindows();
  const { isFullscreenEnabled, requestFullscreen } = useFullscreen();

  const { t } = useI18n();

  const props = defineProps<{
    id: string;
    component: string;
  }>();

  provide('windowId', toRef(props, 'id'));

  const windowRef = ref<HTMLDivElement | null>(null);
  const { handleDragStart } = useDraggableWindow(windowRef, props.id);

  const windowState: Ref<WindowState> = computed(() => {
    return openedWindows.value[props.id]!;
  });

  const isPlayerWindow = computed(() => props.id === Win.PLAYER);
  const isCompactPlayer = computed(() => isTauri() && isCompactMode.value && isPlayerWindow.value);
  const usesNativeWindowDrag = computed(
    () => isTauri() && isCompactMode.value && (isPlayerWindow.value || props.id === Win.LOADING),
  );

  const style = computed<CSSProperties>(() => {
    if (isCompactPlayer.value) {
      return {
        zIndex: windowState.value.zIndex,
        position: 'relative',
        left: '0px',
        top: '0px',
        transform: '',
        width: '100%',
        maxWidth: 'none',
        maxHeight: 'none',
        height: 'auto',
      };
    }

    return {
      zIndex: windowState.value.zIndex,
      position: 'absolute',
      left: `${windowState.value.x}px`,
      top: `${windowState.value.y}px`,
      transform: '',
      width: `${windowState.value.width}px`,
      maxWidth:
        windowState.value.width > 0 && windowState.value.width <= 320
          ? `${windowState.value.width}px`
          : 'none',
      maxHeight: windowState.value.height ? `${windowState.value.height}px` : 'none',
      height: windowState.value.height ? `${actualHeight.value}px` : 'auto',
    };
  });

  const isActive = computed(() => activeWindow.value === props.id);
  const actualHeight = ref(windowState.value.height ?? 0);

  const windowTitle = computed(() => {
    const { title, titleKey } = windowState.value;
    return title ? title : titleKey ? t(titleKey) : ' ';
  });

  const showMinimizeButton = computed(() => {
    return (
      windowState.value.headerButtons === undefined ||
      windowState.value.headerButtons?.includes(WindowHeaderButtons.BTN_MINIMIZE)
    );
  });

  const showMaximizeButton = computed(() => {
    return (
      windowState.value.headerButtons?.includes(WindowHeaderButtons.BTN_MAXIMIZE) &&
      isFullscreenEnabled
    );
  });

  const showCloseButton = computed(() => {
    return (
      windowState.value.headerButtons === undefined ||
      windowState.value.headerButtons?.includes(WindowHeaderButtons.BTN_CLOSE)
    );
  });

  const windowIcon = computed(() => getWindowIcon(windowState.value));

  function onHeaderPointerDown(e: PointerEvent): void {
    if (usesNativeWindowDrag.value) {
      return;
    }
    handleDragStart(e);
  }

  function toggleFullScreen(): void {
    requestFullscreen();
  }

  function pullUp(): void {
    pullUpWindow(props.id);
  }

  function minimize(): void {
    if (isTauri() && isPlayerWindow.value) {
      void minimizeNativeWindow();
      return;
    }
    minimizeWindow(props.id);
  }

  function close(): void {
    if (isTauri() && isPlayerWindow.value) {
      void hideToTray();
      return;
    }
    emit('closed');
    closeWindow(props.id);
  }

  const calculateHeight = (): void => {
    if (!windowState.value.height) return;

    const viewportH = window.visualViewport?.height ?? window.innerHeight;
    const availableSpace = viewportH - 28 - 30;
    const maxAllowedHeight = Math.max(40, availableSpace);

    actualHeight.value = Math.min(windowState.value.height, maxAllowedHeight);
  };

  let lastCompactHeight = 0;
  let compactObserver: ResizeObserver | null = null;

  const syncCompactPlayerSize = (): void => {
    if (!isCompactPlayer.value || !windowRef.value) return;
    const h = Math.ceil(windowRef.value.offsetHeight);
    if (h > 0 && h !== lastCompactHeight) {
      lastCompactHeight = h;
      void resizeDesktopWindow(windowState.value.width, h);
    }
  };

  watch(
    isCompactPlayer,
    compact => {
      if (compact) {
        lastCompactHeight = 0;
        syncCompactPlayerSize();
      }
    },
    { flush: 'post' },
  );

  onMounted(() => {
    calculateHeight();
    if (isPlayerWindow.value && windowRef.value && typeof ResizeObserver !== 'undefined') {
      compactObserver = new ResizeObserver(() => {
        syncCompactPlayerSize();
      });
      compactObserver.observe(windowRef.value);
      syncCompactPlayerSize();
    }
  });

  onUnmounted(() => {
    compactObserver?.disconnect();
    compactObserver = null;
  });

  useEventListener(window, 'resize', calculateHeight);
  if (window.visualViewport) {
    useEventListener(window.visualViewport, 'resize', calculateHeight);
  }

  defineExpose({
    close,
    pullUp,
  });
</script>
