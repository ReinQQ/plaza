export function useFullscreen(): { isFullscreenEnabled: boolean; requestFullscreen: () => void } {
  const isFullscreenEnabled = document.fullscreenEnabled;

  const requestFullscreen = (): void => {
    void document.getElementById('app')?.requestFullscreen();
  };

  return { isFullscreenEnabled, requestFullscreen };
}
