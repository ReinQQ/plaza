export function useNativeAudioPlayer(): {
  playAudio: () => void;
  stopAudio: () => void;
  setVisualCanvas: (_canvas: HTMLCanvasElement) => void;
} {
  return {
    playAudio: () => {},
    stopAudio: () => {},
    setVisualCanvas: () => {},
  };
}
