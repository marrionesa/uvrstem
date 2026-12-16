import { useEffect, useRef, useState } from "react";
import { api, audioFileUrl } from "../services/tauri";
import { useI18n } from "../i18n";

export interface StudioTrack { stem: string; path: string }

interface ResultsStudioProps { tracks: StudioTrack[] }

export default function ResultsStudio({ tracks }: ResultsStudioProps) {
  const { t } = useI18n();
  const audioRefs = useRef<Record<string, HTMLAudioElement | null>>({});
  const [urls, setUrls] = useState<Record<string, string>>({});
  const [playing, setPlaying] = useState(false);
  const [position, setPosition] = useState(0);
  const [duration, setDuration] = useState(0);
  const [masterVolume, setMasterVolume] = useState(1);
  const [muted, setMuted] = useState<Record<string, boolean>>({});
  const [solo, setSolo] = useState<string | null>(null);
  const [volumes, setVolumes] = useState<Record<string, number>>({});
  const [abIndex, setAbIndex] = useState(0);
  const [mixing, setMixing] = useState(false);
  const [mixdownPath, setMixdownPath] = useState("");

  useEffect(() => {
    let disposed = false;
    void Promise.all(tracks.map(async (track) => [track.stem, await audioFileUrl(track.path)] as const))
      .then((entries) => { if (!disposed) setUrls(Object.fromEntries(entries)); })
      .catch(() => { if (!disposed) setUrls({}); });
    return () => { disposed = true; Object.values(audioRefs.current).forEach((audio) => audio?.pause()); };
  }, [tracks]);

  function isAudible(stem: string): boolean {
    return !muted[stem] && (solo === null || solo === stem);
  }

  function applyVolumes() {
    tracks.forEach((track) => {
      const audio = audioRefs.current[track.stem];
      if (audio) {
        audio.volume = isAudible(track.stem) ? (volumes[track.stem] ?? 1) * masterVolume : 0;
        audio.muted = false;
      }
    });
  }

  function togglePlayback() {
    const next = !playing;
    if (next) {
      tracks.forEach((track) => { void audioRefs.current[track.stem]?.play().catch(() => undefined); });
    } else tracks.forEach((track) => audioRefs.current[track.stem]?.pause());
    setPlaying(next);
  }

  function seek(value: number) {
    tracks.forEach((track) => { const audio = audioRefs.current[track.stem]; if (audio) audio.currentTime = value; });
    setPosition(value);
  }

  async function exportMixdown() {
    const firstPath = tracks[0]?.path;
    if (!firstPath) return;
    const outputPath = firstPath.replace(/\.[^./\\]+$/, "") + "_mixdown.wav";
    setMixing(true);
    try { setMixdownPath(await api.mixdownStems(tracks.map((track) => track.path), outputPath, tracks.map((track) => volumes[track.stem] ?? 1))); }
    finally { setMixing(false); }
  }

  useEffect(() => { applyVolumes(); });
  if (tracks.length === 0) return null;
  const comparisonTrack = tracks[abIndex % tracks.length];

  return <section className="card space-y-3" aria-label={t("resultsStudio")}>
    <div className="flex items-center justify-between gap-2">
      <h2 className="font-semibold">{t("resultsStudio")}</h2>
      <button className="btn" onClick={togglePlayback}>{playing ? t("pauseAudio") : t("playAudio")}</button>
    </div>
    <div className="flex items-center gap-2 text-xs text-slate-400">
      <span>{position.toFixed(1)}s</span>
      <input className="flex-1" type="range" min={0} max={duration} step={0.01} value={Math.min(position, duration)} onChange={(event) => seek(Number(event.target.value))} />
      <span>{duration.toFixed(1)}s</span>
    </div>
    <div className="flex items-center gap-3 text-xs">
      <label>{t("masterVolume")} <input type="range" min={0} max={1} step={0.01} value={masterVolume} onChange={(event) => setMasterVolume(Number(event.target.value))} /></label>
      <label><input type="checkbox" checked={solo === comparisonTrack.stem} onChange={() => setSolo(solo === comparisonTrack.stem ? null : comparisonTrack.stem)} /> {t("abCompare")} {comparisonTrack.stem}</label>
      <button className="btn" onClick={() => setAbIndex((index) => (index + 1) % tracks.length)}>{t("switchAlternative")}</button>
      <button className="btn" onClick={() => void exportMixdown()} disabled={mixing}>{mixing ? t("mixing") : t("exportMixdown")}</button>
    </div>
    <div className="space-y-2">
      {tracks.map((track) => <div key={track.stem} className="flex items-center gap-2 text-xs">
        <span className="w-28 truncate">{track.stem}</span>
        <button className="btn" onClick={() => setMuted((old) => ({ ...old, [track.stem]: !old[track.stem] }))}>{muted[track.stem] ? t("unmute") : t("mute")}</button>
        <button className="btn" onClick={() => setSolo(solo === track.stem ? null : track.stem)}>{solo === track.stem ? t("unsolo") : t("solo")}</button>
        <input className="flex-1" type="range" min={0} max={1} step={0.01} value={volumes[track.stem] ?? 1} onChange={(event) => setVolumes((old) => ({ ...old, [track.stem]: Number(event.target.value) }))} aria-label={`${track.stem} ${t("volume")}`} />
        <audio ref={(audio) => { audioRefs.current[track.stem] = audio; }} src={urls[track.stem]} preload="metadata" onLoadedMetadata={(event) => setDuration((current) => Math.max(current, event.currentTarget.duration))} onTimeUpdate={(event) => setPosition(event.currentTarget.currentTime)} onEnded={() => setPlaying(false)} className="hidden" />
      </div>)}
    </div>
    {mixdownPath && <p className="text-xs text-emerald-300">{t("mixdownCreated")}: {mixdownPath}</p>}
  </section>;
}
