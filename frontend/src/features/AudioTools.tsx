import { useState } from "react";
import { useAppStore } from "../stores/appStore";
import { pickDirectory } from "../services/tauri";
import { useI18n } from "../i18n";

/**
 * Audio Tools — batch operations currently limited to what the native engine
 * implements: WAV/FLAC/MP3 export of input files (no inference).
 * Pitch shift / time stretch / alignment are planned (see docs/DEVELOPMENT.md).
 */
export default function AudioTools() {
  const [outDir, setOutDir] = useState("");
  const models = useAppStore((s) => s.models);
  const { t } = useI18n();

  async function chooseDir() {
    const p = await pickDirectory(t("chooseOutput"));
    if (p) setOutDir(p);
  }

  return (
    <div className="max-w-5xl space-y-5">
      <header>
        <h1 className="text-2xl font-semibold">{t("audioTools")}</h1>
        <p className="text-slate-400 text-sm mt-1">
          {t("audioToolsIntro")}
        </p>
      </header>

      <div className="card">
        <div className="label">{t("availableNow")}</div>
        <ul className="text-sm text-slate-300 space-y-1 list-disc list-inside">
          <li>{t("exportPipeline")}</li>
          <li>{t("resampling")}</li>
          <li>{t("downmix")}</li>
        </ul>
        <div className="label mt-4">{t("planned")}</div>
        <ul className="text-sm text-slate-500 space-y-1 list-disc list-inside">
          <li>{t("batchConvert")}</li>
          <li>{t("pitchShift")}</li>
          <li>{t("timeStretch")}</li>
        </ul>
      </div>

      <div className="card">
        <div className="label">{t("catalogContext")}</div>
        <div className="text-sm text-slate-400">
          {models.length} {t("imported")} · {models.filter((m) => m.status === "ready").length} {t("ready")} ·{" "}
          <button className="text-accent-teal underline" onClick={chooseDir}>
            {outDir || t("chooseOutputDir")}
          </button>
        </div>
      </div>
    </div>
  );
}
