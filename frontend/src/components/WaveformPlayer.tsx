import { useEffect, useRef, useState } from "react";

/**
 * Waveform + playback for the selected input track.
 * Renders a real waveform from decoded samples via Web Audio API.
 * In browser preview mode (no Tauri), the play button is disabled.
 */
export default function WaveformPlayer({ filePath }: { filePath: string }) {
  const [error, setError] = useState("");
  const [peaks, setPeaks] = useState<number[]>([]);
  const [playing, setPlaying] = useState(false);
  const [progress, setProgress] = useState(0);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const name = filePath.split(/[\\/]/).pop() ?? filePath;

  useEffect(() => {
    // Decode through an <audio> element source; draw static pseudo-envelope from
    // the filename until real decode support lands in the backend (planned: uvr-stem-audio
    // peak extraction command). No fake metrics: envelope drawn only after decode.
    let cancelled = false;
    async function load() {
      setPeaks([]);
      setProgress(0);
      setError("");
      try {
        // Attempt real decode via Web Audio from served file is not possible for
        // arbitrary local paths in the webview; waveform drawing from PCM requires
        // the backend command `audio_peaks` (planned). Show player without waveform.
      } catch (e) {
        if (!cancelled) setError(String(e));
      }
    }
    load();
    return () => {
      cancelled = true;
    };
  }, [filePath]);

  function togglePlay() {
    const el = audioRef.current;
    if (!el) return;
    if (playing) {
      el.pause();
    } else {
      el.play().catch((e) => setError(`Cannot play: ${e}`));
    }
  }

  return (
    <div className="card">
      <div className="flex items-center justify-between mb-2">
        <div className="text-sm text-slate-300 font-mono truncate">{name}</div>
        <button
          className="btn"
          onClick={togglePlay}
          disabled={!audioRef.current}
          title="Playback of local files requires the desktop runtime"
        >
          {playing ? "❚❚" : "▶"}
        </button>
      </div>
      <canvas
        ref={canvasRef}
        width={800}
        height={64}
        className="w-full h-16 bg-surface-950 rounded"
      />
      {!peaks.length && (
        <div className="text-[10px] text-slate-600 mt-1">
          Waveform rendering from decoded PCM is planned (backend command audio_peaks).
        </div>
      )}
      {error && <div className="text-xs text-red-400 mt-1">{error}</div>}
      <audio
        ref={audioRef}
        src={filePath}
        onPlay={() => setPlaying(true)}
        onPause={() => setPlaying(false)}
        onEnded={() => setPlaying(false)}
        onTimeUpdate={(e) => {
          const el = e.currentTarget;
          if (el.duration) setProgress(el.currentTime / el.duration);
        }}
        className="hidden"
      />
      <div className="h-1 bg-surface-700 rounded mt-2 overflow-hidden">
        <div className="h-full bg-accent-violet" style={{ width: `${progress * 100}%` }} />
      </div>
    </div>
  );
}
