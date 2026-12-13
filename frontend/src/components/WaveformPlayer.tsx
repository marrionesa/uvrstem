import { useEffect, useRef, useState } from "react";
import { api, audioFileUrl } from "../services/tauri";
import { useI18n } from "../i18n";

interface WaveformPlayerProps {
  filePath: string;
  title?: string;
  collapsed?: boolean;
}

function formatTime(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  const wholeSeconds = Math.floor(seconds % 60);
  return `${minutes}:${wholeSeconds.toString().padStart(2, "0")}`;
}

function errorText(cause: unknown): string {
  return cause instanceof Error ? cause.message : String(cause);
}

function AudioPlayer({ filePath, title }: { filePath: string; title?: string }) {
  const { t } = useI18n();
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [sourceUrl, setSourceUrl] = useState("");
  const [peaks, setPeaks] = useState<number[]>([]);
  const [playing, setPlaying] = useState(false);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [loading, setLoading] = useState(true);
  const [waveformError, setWaveformError] = useState("");
  const [playbackError, setPlaybackError] = useState("");
  const name = title ?? filePath.split(/[\\/]/).pop() ?? filePath;

  useEffect(() => {
    let disposed = false;
    setSourceUrl("");
    setPeaks([]);
    setCurrentTime(0);
    setDuration(0);
    setLoading(true);
    setWaveformError("");
    setPlaybackError("");
    audioRef.current?.pause();

    void audioFileUrl(filePath)
      .then((url) => {
        if (!disposed) setSourceUrl(url);
      })
      .catch((cause: unknown) => {
        if (!disposed) setPlaybackError(`${t("audioAccessError")} ${errorText(cause)}`);
      });
    void api.audioPeaks(filePath)
      .then((waveform) => {
        if (disposed) return;
        setPeaks(waveform.peaks);
        setDuration(waveform.duration_seconds);
      })
      .catch((cause: unknown) => {
        if (!disposed) setWaveformError(`${t("waveformDecodeError")} ${errorText(cause)}`);
      })
      .finally(() => {
        if (!disposed) setLoading(false);
      });

    return () => {
      disposed = true;
      audioRef.current?.pause();
    };
  }, [filePath, t]);

  useEffect(() => {
    const canvas = canvasRef.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context) return;

    context.clearRect(0, 0, canvas.width, canvas.height);
    const widthPerPeak = canvas.width / Math.max(peaks.length, 1);
    peaks.forEach((peak, index) => {
      const height = Math.max(1, Math.min(1, peak) * canvas.height * 0.9);
      context.fillStyle = index < (currentTime / Math.max(duration, 1)) * peaks.length
        ? "#12d9e8"
        : "#475569";
      context.fillRect(
        index * widthPerPeak,
        (canvas.height - height) / 2,
        Math.max(1, widthPerPeak * 0.72),
        height,
      );
    });
  }, [currentTime, duration, peaks]);

  function togglePlay() {
    const audio = audioRef.current;
    if (!audio) return;
    if (playing) {
      audio.pause();
    } else {
      void audio.play().catch((cause: unknown) => {
        setPlaybackError(`${t("playbackError")} ${errorText(cause)}`);
      });
    }
  }

  function seek(value: number) {
    const audio = audioRef.current;
    if (!audio || !Number.isFinite(value)) return;
    audio.currentTime = value;
    setCurrentTime(value);
  }

  return (
    <div className="card space-y-2">
      <div className="flex items-center justify-between gap-2">
        <div className="min-w-0 truncate text-sm text-slate-300">{name}</div>
        <button
          type="button"
          className="btn shrink-0"
          onClick={togglePlay}
          disabled={!sourceUrl || Boolean(playbackError)}
          aria-label={playing ? t("pauseAudio") : t("playAudio")}
        >
          {playing ? "❚❚" : "▶"}
        </button>
      </div>
      <canvas
        ref={canvasRef}
        width={800}
        height={64}
        aria-hidden="true"
        className="h-16 w-full rounded bg-surface-950"
      />
      <div className="flex items-center gap-2 text-[10px] text-slate-500">
        <span>{formatTime(currentTime)}</span>
        <input
          type="range"
          min={0}
          max={Math.max(duration, 0)}
          step={0.1}
          value={Math.min(currentTime, duration)}
          aria-label={t("seekAudio")}
          disabled={!sourceUrl || duration <= 0}
          onChange={(event) => seek(Number(event.currentTarget.value))}
          className="h-1 min-w-0 flex-1 accent-accent-violet"
        />
        <span>{formatTime(duration)}</span>
      </div>
      {loading && <div className="text-[10px] text-slate-500">{t("loadingAudioPreview")}</div>}
      {waveformError && <div role="alert" className="text-xs text-amber-300">{waveformError}</div>}
      {playbackError && <div role="alert" className="text-xs text-red-400">{playbackError}</div>}
      <audio
        ref={audioRef}
        src={sourceUrl || undefined}
        preload="metadata"
        onPlay={() => setPlaying(true)}
        onPause={() => setPlaying(false)}
        onEnded={() => setPlaying(false)}
        onLoadedMetadata={(event) => {
          if (Number.isFinite(event.currentTarget.duration)) {
            setDuration(event.currentTarget.duration);
          }
        }}
        onTimeUpdate={(event) => setCurrentTime(event.currentTarget.currentTime)}
        onError={() => {
          if (sourceUrl) setPlaybackError(t("playbackError"));
        }}
        className="hidden"
      />
    </div>
  );
}

export default function WaveformPlayer({ filePath, title, collapsed = false }: WaveformPlayerProps) {
  const [expanded, setExpanded] = useState(!collapsed);
  const summary = title ?? filePath.split(/[\\/]/).pop() ?? filePath;

  if (!collapsed) {
    return <AudioPlayer filePath={filePath} title={title} />;
  }

  return (
    <details
      className="rounded border border-surface-700 bg-surface-900"
      onToggle={(event) => setExpanded(event.currentTarget.open)}
    >
      <summary className="cursor-pointer px-3 py-2 text-sm text-slate-300 hover:text-white">
        {summary}
      </summary>
      {expanded && <AudioPlayer filePath={filePath} title={title} />}
    </details>
  );
}
