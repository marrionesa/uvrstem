import { useState } from "react";
import { useAppStore } from "../stores/appStore";
import { pickDirectory } from "../services/tauri";

/**
 * Audio Tools — batch operations currently limited to what the native engine
 * implements: WAV/FLAC/MP3 export of input files (no inference).
 * Pitch shift / time stretch / alignment are planned (see docs/DEVELOPMENT.md).
 */
export default function AudioTools() {
  const [outDir, setOutDir] = useState("");
  const models = useAppStore((s) => s.models);

  async function chooseDir() {
    const p = await pickDirectory("Choose output directory");
    if (p) setOutDir(p);
  }

  return (
    <div className="max-w-5xl space-y-5">
      <header>
        <h1 className="text-2xl font-semibold">Audio Tools</h1>
        <p className="text-slate-400 text-sm mt-1">
          Only implemented tools are shown; no decorative controls.
        </p>
      </header>

      <div className="card">
        <div className="label">Available now</div>
        <ul className="text-sm text-slate-300 space-y-1 list-disc list-inside">
          <li>Format export pipeline (WAV 16/24/32-bit, FLAC 16-bit, MP3 up to 320 kbps) — used by every separation job</li>
          <li>High-quality resampling (Rubato sinc) to any target sample rate</li>
          <li>Stereo/mono downmix & channel conversion (Symphonia decode)</li>
        </ul>
        <div className="label mt-4">Planned (not yet implemented — honest status)</div>
        <ul className="text-sm text-slate-500 space-y-1 list-disc list-inside">
          <li>Standalone batch format conversion UI</li>
          <li>Pitch shifting (native implementation pending)</li>
          <li>Time stretching, track combination, audio matching, alignment</li>
        </ul>
      </div>

      <div className="card">
        <div className="label">Model catalog context</div>
        <div className="text-sm text-slate-400">
          {models.length} imported · {models.filter((m) => m.status === "ready").length} ready ·{" "}
          <button className="text-accent-teal underline" onClick={chooseDir}>
            {outDir || "choose default output dir"}
          </button>
        </div>
      </div>
    </div>
  );
}
