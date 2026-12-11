import { useState } from "react";
import { useAppStore } from "../stores/appStore";
import { api, openExternalUrl, pickDirectory, pickFile } from "../services/tauri";
import { useI18n } from "../i18n";

const AUDIO_EXTS = ["wav", "mp3", "flac", "ogg", "m4a", "aac", "wma", "aiff", "opus", "webm"];
/** Length of the input processed when sample mode is enabled. */
const SAMPLE_SECONDS = 30;

export default function SeparationWorkspace() {
  const models = useAppStore((s) => s.models);
  const jobs = useAppStore((s) => s.jobs);
  const setSection = useAppStore((s) => s.setSection);
  const { t } = useI18n();
  const [inputPath, setInputPath] = useState("");
  const [outputDir, setOutputDir] = useState("");
  const readyModels = models.filter((m) => m.status === "ready");
  const [modelId, setModelId] = useState("");
  const [segmentSize, setSegmentSize] = useState(256);
  const [overlap, setOverlap] = useState(0.25);
  const [format, setFormat] = useState<"wav" | "flac" | "mp3">("wav");
  const [bitrate, setBitrate] = useState(320);
  const [useGpu, setUseGpu] = useState(false);
  const [vocalsOnly, setVocalsOnly] = useState(false);
  const [instrumentalOnly, setInstrumentalOnly] = useState(false);
  const [sampleMode, setSampleMode] = useState(false);
  // GPU inference needs a CUDA provider reported as available by the backend.
  const gpuAvailable = useAppStore((s) => s.providers.some((p) => p.kind === "cuda" && p.available));
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [lastJobId, setLastJobId] = useState<number | null>(null);
  const [menuAnchor, setMenuAnchor] = useState<"header" | "settings" | null>(null);
  const lastJob = lastJobId === null ? null : jobs[lastJobId];

  async function chooseInput() {
    setError("");
    try {
      const path = await pickFile(t("selectInput"), AUDIO_EXTS);
      if (path) setInputPath(path);
    } catch (e) {
      setError(`${t("inputDialogError")} ${String(e)}`);
    }
  }

  async function chooseOutput() {
    setError("");
    try {
      const path = await pickDirectory(t("chooseOutput"));
      if (path) setOutputDir(path);
    } catch (e) {
      setError(`${t("outputDialogError")} ${String(e)}`);
    }
  }

  async function start() {
    setError("");
    if (!inputPath) return setError(t("inputError"));
    if (!outputDir) return setError(t("outputError"));
    if (!modelId) return setError(t("modelError"));
    if (vocalsOnly && instrumentalOnly) return setError(t("bothStemsError"));
    if (useGpu && !gpuAvailable) return setError(t("gpuUnavailable"));
    setBusy(true);
    try {
      const id = await api.submitJob({
        inputPath, outputDir, modelId, segmentSize, overlap, exportFormat: format, mp3Bitrate: bitrate,
        useGpu,
        exportStems: vocalsOnly ? "vocals" : instrumentalOnly ? "instrumental" : "both",
        sampleSeconds: sampleMode ? SAMPLE_SECONDS : null,
      });
      setLastJobId(id);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="mx-auto max-w-3xl">
      <div className="relative">
      <header className="compact-brand">
        <img className="brand-logo" src="/uvrstem-logo.jpg" alt="UVR Stem" />
        <div className="brand-caption">SEPARACIÓN DE AUDIO CON IA</div>
        <div className="header-menu-anchor">
            <button className="more-button" onClick={() => setMenuAnchor((value) => value === "header" ? null : "header")} aria-label={t("menuSettings")}>⋮</button>
          {menuAnchor === "header" && <>
            <button className="menu-backdrop" onClick={() => setMenuAnchor(null)} aria-label="Cerrar menú" />
            <nav className="more-menu more-menu--header">
              <button onClick={() => { setSection("models"); setMenuAnchor(null); }}>{t("menuModels")}</button>
              <button onClick={() => { setSection("queue"); setMenuAnchor(null); }}>{t("menuQueue")}</button>
              <button onClick={() => { setSection("tools"); setMenuAnchor(null); }}>{t("menuTools")}</button>
              <button onClick={() => { setSection("hardware"); setMenuAnchor(null); }}>{t("menuHardware")}</button>
              <button onClick={() => { setSection("settings"); setMenuAnchor(null); }}>{t("menuSettings")}</button>
            </nav>
          </>}
        </div>
      </header>

      </div>

      <section className="compact-file-list">
        <div className="file-row">
          <button className="file-label" onClick={chooseInput}>{t("selectInput")}</button>
          <div className="file-value" title={inputPath}>{inputPath || t("chooseAudio")}</div>
          <button className="browse-button" onClick={chooseInput} aria-label={t("browseFile")}>▰</button>
        </div>
        <div className="file-row">
          <button className="file-label" onClick={chooseOutput}>{t("selectOutput")}</button>
          <div className="file-value" title={outputDir}>{outputDir || t("chooseDestination")}</div>
          <button className="browse-button" onClick={chooseOutput} aria-label={t("browseFolder")}>▰</button>
        </div>
      </section>

      <div className="format-row" role="radiogroup" aria-label={t("outputFormat")}>
        {(["wav", "flac", "mp3"] as const).map((value) => <label key={value}>
          <input type="radio" name="format" checked={format === value} onChange={() => setFormat(value)} /> {value.toUpperCase()}
        </label>)}
      </div>

      <section className="compact-settings">
        <label><span>{t("processingMethod")}</span><select value="MDX-Net" disabled><option>MDX-Net</option></select></label>
        <label><span>{t("chunkSize")}</span><select value={segmentSize} onChange={(e) => setSegmentSize(Number(e.target.value))}>
          {[128, 256, 384, 512, 768, 1024].map((n) => <option key={n} value={n}>{n}</option>)}
        </select></label>
        <label><span>{t("overlapLabel")}</span><select value={overlap} onChange={(e) => setOverlap(Number(e.target.value))}>
          <option value={0}>0</option><option value={0.25}>0.25</option><option value={0.5}>0.50</option><option value={0.75}>0.75</option>
        </select></label>
      </section>

      <section className="compact-model-options">
        <div className="model-choice">
          <label htmlFor="model-select">{t("modelLabel")}</label>
          <div className="model-select-row">
            <select id="model-select" value={modelId} onChange={(e) => setModelId(e.target.value)}>
              <option value="">{t("selectModel")}</option>
              {readyModels.map((model) => <option key={model.id} value={model.id}>{model.display_name}</option>)}
            </select>
            <button title={t("downloadModels")} onClick={() => setSection("models")}>＋</button>
          </div>
          {readyModels.length === 0 && <button className="empty-model-hint" onClick={() => setSection("models")}>{t("downloadToStart")}</button>}
        </div>
        <div className="quick-options">
          <label title={gpuAvailable ? undefined : t("gpuUnavailable")}>
            <input type="checkbox" checked={useGpu} disabled={!gpuAvailable} onChange={(e) => setUseGpu(e.target.checked)} /> {t("gpuConversion")}
          </label>
          <label><input type="checkbox" checked={vocalsOnly} onChange={(e) => { setVocalsOnly(e.target.checked); if (e.target.checked) setInstrumentalOnly(false); }} /> {t("vocalsOnly")}</label>
          <label><input type="checkbox" checked={instrumentalOnly} onChange={(e) => { setInstrumentalOnly(e.target.checked); if (e.target.checked) setVocalsOnly(false); }} /> {t("instrumentalOnly")}</label>
          <label><input type="checkbox" checked={sampleMode} onChange={(e) => setSampleMode(e.target.checked)} /> {t("sampleMode")}</label>
        </div>
        <div className="saved-settings">
          <label htmlFor="saved-settings">{t("savedSettings")}</label>
          <select id="saved-settings" defaultValue=""><option value="">{t("chooseOption")}</option><option>{t("defaultOption")}</option></select>
        </div>
      </section>

      {format === "mp3" && <div className="bitrate-row"><label>{t("mp3Quality")}</label><select value={bitrate} onChange={(e) => setBitrate(Number(e.target.value))}>{[128, 192, 256, 320].map((n) => <option key={n}>{n}</option>)}</select> kbps</div>}

      <div className="start-row">
        <div className="settings-anchor">
          <button className="utility-button settings-button" onClick={() => setMenuAnchor((value) => value === "settings" ? null : "settings")} title={t("menuSettings")} aria-label={t("menuSettings")}>⚙</button>
          {menuAnchor === "settings" && <>
            <button className="menu-backdrop" onClick={() => setMenuAnchor(null)} aria-label="Cerrar menú" />
            <nav className="more-menu more-menu--settings">
              <button onClick={() => { setSection("models"); setMenuAnchor(null); }}>{t("menuModels")}</button>
              <button onClick={() => { setSection("queue"); setMenuAnchor(null); }}>{t("menuQueue")}</button>
              <button onClick={() => { setSection("tools"); setMenuAnchor(null); }}>{t("menuTools")}</button>
              <button onClick={() => { setSection("hardware"); setMenuAnchor(null); }}>{t("menuHardware")}</button>
              <button onClick={() => { setSection("settings"); setMenuAnchor(null); }}>{t("menuSettings")}</button>
            </nav>
          </>}
        </div>
        <button className="start-button" onClick={start} disabled={busy || !inputPath || !outputDir || !modelId}>{busy ? t("processing") : t("startProcessing")}</button>
        <button className="utility-button" onClick={() => setSection("queue")} title={t("viewQueue")}>■</button>
      </div>

      {error && <div className="compact-error">{error}</div>}
      {lastJob && <button className="job-status" onClick={() => setSection("queue")}>
        <span>{lastJob.stage || lastJob.status} · {Math.round(lastJob.fraction * 100)}%</span>
        <span className="job-progress"><i style={{ width: `${lastJob.fraction * 100}%` }} /></span>
        {lastJob.error && <span className="text-red-400">{lastJob.error}</span>}
        {lastJob.outputs.map((output, i) => <span key={i}>{output.stem}: {output.path}</span>)}
      </button>}
      <footer className="compact-footer">
        UVR Stem · <a
          href="https://github.com/marrionesa/uvrstem"
          target="_blank"
          rel="noreferrer"
          onClick={(event) => {
            event.preventDefault();
            void openExternalUrl("https://github.com/marrionesa/uvrstem").catch((e) => {
              setError(`No se pudo abrir el enlace: ${String(e)}`);
            });
          }}
          className="text-cyan-400 hover:text-accent-violet hover:underline"
        >Mario R · @marrionesa</a> · {t("footer")}
      </footer>
    </div>
  );
}
