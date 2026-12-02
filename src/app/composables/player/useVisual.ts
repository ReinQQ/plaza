export function useVisual(): {
  startVisual: (audio: HTMLAudioElement, cvs: HTMLCanvasElement) => void;
  stopVisual: () => void;
} {
  const VISUAL_BARS = 'rgba(255,255,255,0.6)';
  const MAX_FREQ_VISUAL = 14000;

  let canvasWidth = 0;
  let canvasHeight = 0;
  let visualBars = 0;
  let visualEnabled = false;
  let context: AudioContext | null = null;
  let analyser: AnalyserNode | null = null;
  let source: MediaElementAudioSourceNode | null = null;
  let canvas: HTMLCanvasElement | null = null;
  let canvasContext: CanvasRenderingContext2D | null = null;

  function startVisual(audio: HTMLAudioElement, cvs: HTMLCanvasElement): void {
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) return;

    if (!context) {
      context = new AudioCtx();
    }
    if (context.state === 'suspended') {
      void context.resume();
    }

    if (!analyser) {
      analyser = context.createAnalyser();
    }

    if (!source) {
      source = context.createMediaElementSource(audio);
    }

    source.connect(context.destination);
    source.connect(analyser);

    canvas = cvs;
    canvasContext = canvas.getContext('2d');
    canvas.width = canvas.clientWidth;
    canvas.height = canvas.clientHeight;
    canvasWidth = canvas.width;
    canvasHeight = canvas.height;
    analyser.fftSize = 512;

    calcVisualFreqs();
    visualEnabled = true;
    visualize();
  }

  function calcVisualFreqs(): void {
    if (!context || !analyser) return;
    visualBars = 0;
    const sampleRate = context.sampleRate;
    const freqStep = sampleRate / (analyser.frequencyBinCount * 2);
    let endFreq = freqStep;

    while (endFreq + freqStep < MAX_FREQ_VISUAL) {
      endFreq += freqStep;
      visualBars += 1;
    }
  }

  function visualize(): void {
    if (!visualEnabled || !canvas || !canvasContext || !analyser) {
      return;
    }

    requestAnimationFrame(visualize);
    canvasContext.clearRect(0, 0, canvas.clientWidth, canvas.clientHeight);

    const frequencyData = new Uint8Array(analyser.frequencyBinCount);
    analyser.getByteFrequencyData(frequencyData);

    const barCount = Math.max(1, visualBars);
    for (let i = 0; i < barCount; i++) {
      const value = frequencyData[i] ?? 0;
      const height = Math.ceil((canvasHeight * value) / 255);
      const width = Math.ceil(canvasWidth / barCount);
      canvasContext.fillStyle = VISUAL_BARS;
      canvasContext.fillRect(i * width, canvasHeight - height, width, height);
    }
  }

  function stopVisual(): void {
    visualEnabled = false;

    if (canvas && canvasContext) {
      canvasContext.clearRect(0, 0, canvas.clientWidth, canvas.clientHeight);
    }
    canvasContext = null;
    canvas = null;

    analyser?.disconnect();
    source?.disconnect();
    analyser = null;
    source = null;
  }

  return {
    startVisual,
    stopVisual,
  };
}
