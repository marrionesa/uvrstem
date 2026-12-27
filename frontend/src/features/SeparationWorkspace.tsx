import { useEffect, useRef, useState } from "react";
import { useAppStore } from "../stores/appStore";
import { api, listenFileDrops, openExternalUrl, pickDirectory, pickFiles } from "../services/tauri";
import WaveformPlayer from "../components/WaveformPlayer";
import ResultsStudio from "../components/ResultsStudio";
import { useI18n } from "../i18n";
import packageInfo from "../../package.json";

const AUDIO_EXTS = ["wav", "mp3", "flac", "ogg", "m4a", "aac", "wma", "aiff", "opus", "webm"];
/** Length of the input processed when sample mode is enabled. */
const SAMPLE_SECONDS = 30;
const SETTINGS_STORAGE_KEY = "uvr-stem-processing-settings";

type ExportFormat = "wav" | "flac" | "mp3";

interface ProcessingPreferences {
  outputDir: string;
  format: ExportFormat;
  segmentSize: number;
  overlap: number;
  bitrate: number;
  modelId: string;
  useGpu: boolean;
  cpuFallback: boolean;
  stemSelection: "both" | "vocals" | "instrumental";
  sampleMode: boolean;
  filenameTemplate: string;
  separateJobFolder: boolean;
}

interface ProcessingPreset {
  id: string;
  name: string;
  preferences: ProcessingPreferences;
}

interface StoredProcessingData {
  preferences: ProcessingPreferences;
  presets: ProcessingPreset[];
  selectedPresetId: string;
}

const DEFAULT_PREFERENCES: ProcessingPreferences = {
  outputDir: "",
  format: "wav",
  segmentSize: 256,
  overlap: 0.25,
  bitrate: 320,
  modelId: "",
  useGpu: false,
  cpuFallback: true,
  stemSelection: "both",
  sampleMode: false,
  filenameTemplate: "",
  separateJobFolder: false,
};

function isSupportedAudioPath(path: string): boolean {
  const fileName = path.split(/[\\/]/).pop() ?? "";
  const extension = fileName.split(".").pop()?.toLowerCase();
  return extension !== undefined && AUDIO_EXTS.includes(extension);
}

function fileNameFromPath(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isProcessingPreferences(value: unknown): value is ProcessingPreferences {
  return isRecord(value)
    && typeof value.outputDir === "string"
    && (value.format === "wav" || value.format === "flac" || value.format === "mp3")
    && typeof value.segmentSize === "number"
    && [128, 256, 384, 512, 768, 1024].includes(value.segmentSize)
    && typeof value.overlap === "number"
    && [0, 0.25, 0.5, 0.75].includes(value.overlap)
    && typeof value.bitrate === "number"
    && [128, 192, 256, 320].includes(value.bitrate)
    && typeof value.modelId === "string"
    && typeof value.useGpu === "boolean"
    && typeof value.cpuFallback === "boolean"
    && (value.stemSelection === "both" || value.stemSelection === "vocals" || value.stemSelection === "instrumental")
    && typeof value.sampleMode === "boolean"
    && typeof value.filenameTemplate === "string"
    && typeof value.separateJobFolder === "boolean";
}

function isProcessingPreset(value: unknown): value is ProcessingPreset {
  return isRecord(value)
    && typeof value.id === "string"
    && typeof value.name === "string"
    && isProcessingPreferences(value.preferences);
}

function loadProcessingData(): { data: StoredProcessingData; error: string } {
  const defaults: StoredProcessingData = {
    preferences: { ...DEFAULT_PREFERENCES },
    presets: [],
    selectedPresetId: "",
  };
  try {
    let raw: string | null;
    try { raw = window.localStorage.getItem(SETTINGS_STORAGE_KEY); } catch { raw = null; }
    if (!raw) return { data: defaults, error: "" };

    const parsed: unknown = JSON.parse(raw);
    if (!isRecord(parsed)
      || !isProcessingPreferences(parsed.preferences)
      || !Array.isArray(parsed.presets)
      || !parsed.presets.every(isProcessingPreset)
      || typeof parsed.selectedPresetId !== "string") {
      throw new Error("Los ajustes guardados tienen un formato no válido.");
    }

    const presets = parsed.presets.filter(isProcessingPreset);
    const selectedPresetId = presets.some((preset) => preset.id === parsed.selectedPresetId)
      ? parsed.selectedPresetId
      : "";
    return {
      data: {
        preferences: parsed.preferences,
        presets,
        selectedPresetId,
      },
      error: "",
    };
  } catch (error) {
    return {
      data: defaults,
      error: error instanceof Error ? error.message : String(error),
    };
  }
}

export default function SeparationWorkspace() {
  const models = useAppStore((s) => s.models);
  const jobs = useAppStore((s) => s.jobs);
  const submitJob = useAppStore((s) => s.submitJob);
  const setSection = useAppStore((s) => s.setSection);
  const { t } = useI18n();
  const [inputPaths, setInputPaths] = useState<string[]>([]);
  const [previewInputPath, setPreviewInputPath] = useState("");
  const readyModels = models.filter((m) => m.status === "ready" && (m.arch === "mdx" || m.arch === "mdxc" || m.arch === "demucs"));
  const [initialProcessingData] = useState(loadProcessingData);
  const [storedData, setStoredData] = useState(initialProcessingData.data);
  const [storageError, setStorageError] = useState(initialProcessingData.error);
  const skipInitialSave = useRef(true);
  const { preferences, presets, selectedPresetId } = storedData;
  const selectedModel = readyModels.find((model) => model.id === preferences.modelId);
  const readyMdxModels = readyModels.filter((model) => model.arch === "mdx");
  const [presetName, setPresetName] = useState("");
  const [useGpu, setUseGpu] = useState(false);
  const [cpuFallback, setCpuFallback] = useState(true);
  const [vocalsOnly, setVocalsOnly] = useState(false);
  const [instrumentalOnly, setInstrumentalOnly] = useState(false);
  const [sampleMode, setSampleMode] = useState(false);
  const [secondaryModelId, setSecondaryModelId] = useState("");
  const secondaryModel = readyModels.find((model) => model.id === secondaryModelId);
  const secondaryCapabilities = secondaryModel?.stem_capabilities ?? [];
  const [secondaryStem, setSecondaryStem] = useState("Vocals");
  const [secondaryOutputStem, setSecondaryOutputStem] = useState("Vocals refined");
  const [estimatedMemoryBytes, setEstimatedMemoryBytes] = useState<number | null>(null);
  const [memoryEstimateError, setMemoryEstimateError] = useState("");
  const [resourceRecommendation, setResourceRecommendation] = useState("");
  // GPU inference needs a CUDA provider reported as available by the backend.
  const gpuAvailable = useAppStore((s) => s.providers.some((p) => p.kind === "cuda" && p.available));
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [lastJobId, setLastJobId] = useState<number | null>(null);
  const [menuAnchor, setMenuAnchor] = useState<"header" | "settings" | null>(null);
  const lastJob = lastJobId === null ? null : jobs[lastJobId];
  const previewPath = inputPaths.includes(previewInputPath)
    ? previewInputPath
    : inputPaths[0] ?? "";
  const memoryEstimateLabel = estimatedMemoryBytes === null
    ? t(preferences.modelId ? "calculatingMemoryEstimate" : "memoryEstimateNeedsModel")
    : `${(estimatedMemoryBytes / (1024 * 1024)).toFixed(0)} MiB`;
  const memoryTooltip = [
    `${t("memoryEstimate")}: ${memoryEstimateLabel}`,
    t("memoryEstimateNote"),
    preferences.segmentSize >= 512 ? t("largeSegmentWarning") : "",
    resourceRecommendation,
    memoryEstimateError ? `${t("memoryEstimateError")} ${memoryEstimateError}` : "",
  ].filter(Boolean).join(" ");

  useEffect(() => {
    let cancelled = false;
    setEstimatedMemoryBytes(null);
    setMemoryEstimateError("");
    setResourceRecommendation("");
    if (!preferences.modelId) return;

    void api.estimateJobMemory({
      modelId: preferences.modelId,
      segmentSize: preferences.segmentSize,
      overlap: preferences.overlap,
      inputPath: previewPath || null,
      sampleSeconds: sampleMode ? SAMPLE_SECONDS : null,
      exportStems: selectedModel?.arch === "demucs" ? "both" : vocalsOnly ? "vocals" : instrumentalOnly ? "instrumental" : "both",
    })
      .then((report) => {
        if (!cancelled) {
          setEstimatedMemoryBytes(report.estimate.model_weights_bytes
            + report.estimate.decoded_audio_bytes
            + report.estimate.stft_bytes
            + report.estimate.inference_bytes
            + report.estimate.output_bytes
            + report.estimate.temporary_bytes);
          setResourceRecommendation(report.recommendation);
        }
      })
      .catch((cause: unknown) => {
        if (!cancelled) setMemoryEstimateError(String(cause));
      });

    return () => {
      cancelled = true;
    };
  }, [preferences.modelId, preferences.segmentSize, preferences.overlap, previewPath, sampleMode, vocalsOnly, instrumentalOnly]);

  function addInputPaths(paths: string[]) {
    const supportedPaths = paths.filter(isSupportedAudioPath);
    const unsupportedCount = paths.length - supportedPaths.length;
    if (supportedPaths.length > 0) {
      setInputPaths((current) => Array.from(new Set([...current, ...supportedPaths])));
    }
    if (unsupportedCount > 0) {
      setError(`${t("unsupportedAudioFiles")} (${unsupportedCount})`);
    } else if (supportedPaths.length > 0) {
      setError("");
    }
  }

  useEffect(() => {
    if (skipInitialSave.current) {
      skipInitialSave.current = false;
      return;
    }
    try {
      window.localStorage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(storedData));
      setStorageError("");
    } catch (error) {
      setStorageError(error instanceof Error ? error.message : String(error));
    }
  }, [storedData]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listenFileDrops(addInputPaths)
      .then((cleanup) => {
        if (disposed) cleanup();
        else unlisten = cleanup;
      })
      .catch((cause) => {
        if (!disposed) setError(`${t("dropInputError")} ${String(cause)}`);
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [t]);

  function updatePreference<K extends keyof ProcessingPreferences>(
    key: K,
    value: ProcessingPreferences[K],
  ) {
    setStoredData((current) => ({
      ...current,
      preferences: { ...current.preferences, [key]: value },
    }));
  }

  async function chooseInput() {
    setError("");
    try {
      const paths = await pickFiles(t("selectInput"), AUDIO_EXTS);
      addInputPaths(paths);
    } catch (e) {
      setError(`${t("inputDialogError")} ${String(e)}`);
    }
  }

  async function chooseOutput() {
    setError("");
    try {
      const path = await pickDirectory(t("chooseOutput"));
      if (path) updatePreference("outputDir", path);
    } catch (e) {
      setError(`${t("outputDialogError")} ${String(e)}`);
    }
  }

  async function start() {
    setError("");
    if (inputPaths.length === 0) return setError(t("inputError"));
    if (!preferences.outputDir) return setError(t("outputError"));
    if (!preferences.modelId || !readyModels.some((model) => model.id === preferences.modelId)) {
      return setError(t("modelError"));
    }
    if (vocalsOnly && instrumentalOnly) return setError(t("bothStemsError"));
    setBusy(true);
    const submittedPaths = new Set<string>();
    const submissionErrors: string[] = [];
    let latestJobId: number | null = null;
    try {
      for (const inputPath of inputPaths) {
        try {
          latestJobId = await submitJob({
            inputPath,
            outputDir: preferences.outputDir,
            modelId: preferences.modelId,
            segmentSize: preferences.segmentSize,
            overlap: preferences.overlap,
            exportFormat: preferences.format,
            mp3Bitrate: preferences.bitrate,
            useGpu,
            cpuFallback,
            exportStems: vocalsOnly ? "vocals" : instrumentalOnly ? "instrumental" : "both",
            sampleSeconds: sampleMode ? SAMPLE_SECONDS : null,
            filenameTemplate: preferences.filenameTemplate,
            separateJobFolder: preferences.separateJobFolder,
      workflow: secondaryModelId && secondaryCapabilities.includes(secondaryStem) ? {
              name: "Secondary refinement",
              stages: [{ id: "secondary-refinement", model_id: secondaryModelId, input_stems: [secondaryStem], output_stems: [secondaryOutputStem] }],
            } : null,
          });
          submittedPaths.add(inputPath);
        } catch (cause) {
          submissionErrors.push(`${fileNameFromPath(inputPath)}: ${String(cause)}`);
        }
      }
      if (latestJobId !== null) setLastJobId(latestJobId);
      setInputPaths((current) => current.filter((path) => !submittedPaths.has(path)));
      setError(submissionErrors.length > 0
        ? `${t("queueSubmissionError")} ${submissionErrors.join("; ")}`
        : "");
    } finally {
      setBusy(false);
    }
  }

  function savePreset() {
    const name = presetName.trim();
    if (!name) return;
    if (presets.some((preset) => preset.name.toLowerCase() === name.toLowerCase())) {
      setError(t("presetExists"));
      return;
    }

    const id = crypto.randomUUID();
    const presetPreferences = {
      ...preferences,
      useGpu,
      cpuFallback,
      stemSelection: vocalsOnly ? "vocals" : instrumentalOnly ? "instrumental" : "both",
      sampleMode,
    } as ProcessingPreferences;
    setStoredData((current) => ({
      ...current,
      presets: [...current.presets, { id, name, preferences: presetPreferences }],
      selectedPresetId: id,
    }));
    setPresetName("");
    setError("");
  }

  function selectPreset(id: string) {
    setError("");
    if (!id) {
      setStoredData((current) => ({ ...current, selectedPresetId: "" }));
      return;
    }
    const preset = presets.find((item) => item.id === id);
    if (!preset) return;
    setStoredData((current) => ({
      ...current,
      preferences: { ...preset.preferences },
      selectedPresetId: id,
    }));
    setUseGpu(preset.preferences.useGpu);
    setCpuFallback(preset.preferences.cpuFallback);
    setVocalsOnly(preset.preferences.stemSelection === "vocals");
    setInstrumentalOnly(preset.preferences.stemSelection === "instrumental");
    setSampleMode(preset.preferences.sampleMode);
  }

  function deleteSelectedPreset() {
    setStoredData((current) => ({
      ...current,
      presets: current.presets.filter((preset) => preset.id !== current.selectedPresetId),
      selectedPresetId: "",
    }));
    setError("");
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
              <button onClick={() => { setSection("about"); setMenuAnchor(null); }}>{t("menuAbout")}</button>
            </nav>
          </>}
        </div>
      </header>

      </div>

      <section className="compact-file-list">
        <div className="file-row">
          <button className="file-label" onClick={chooseInput}>{t("selectInput")}</button>
          <div
            className="file-value"
            title={inputPaths.length > 0 ? inputPaths.join("\n") : t("chooseAudio")}
          >
            {inputPaths.length > 1
              ? `${inputPaths.length} ${t("audioFilesSelected")}`
              : inputPaths[0] || t("chooseAudio")}
          </div>
          <button className="browse-button" onClick={chooseInput} aria-label={t("browseFile")}>▰</button>
        </div>
        {inputPaths.length > 0 && (
          <ul className="selected-inputs">
            {inputPaths.map((path) => (
              <li key={path} title={path}>
                <span>{fileNameFromPath(path)}</span>
                <button
                  type="button"
                  aria-label={`${t("removeInputFile")} ${fileNameFromPath(path)}`}
                  onClick={() => setInputPaths((current) => current.filter((item) => item !== path))}
                >
                  ×
                </button>
              </li>
            ))}
          </ul>
        )}
        {previewPath && (
          <div className="mt-2 space-y-2">
            {inputPaths.length > 1 && (
              <label className="block text-xs text-slate-400">
                {t("choosePreviewInput")}
                <select
                  className="mt-1 h-8 w-full rounded border border-cyan-900/80 bg-[#091320] px-2 text-xs text-slate-200"
                  value={previewPath}
                  onChange={(event) => setPreviewInputPath(event.target.value)}
                >
                  {inputPaths.map((path) => (
                    <option key={path} value={path}>{fileNameFromPath(path)}</option>
                  ))}
                </select>
              </label>
            )}
            <WaveformPlayer
              key={previewPath}
              filePath={previewPath}
              title={`${t("previewInputAudio")}: ${fileNameFromPath(previewPath)}`}
              collapsed
            />
          </div>
        )}
        <div className="file-row">
          <button className="file-label" onClick={chooseOutput}>{t("selectOutput")}</button>
          <div className="file-value" title={preferences.outputDir}>{preferences.outputDir || t("chooseDestination")}</div>
          <button className="browse-button" onClick={chooseOutput} aria-label={t("browseFolder")}>▰</button>
        </div>
      </section>

      <div className="format-row" role="radiogroup" aria-label={t("outputFormat")}>
        {(["wav", "flac", "mp3"] as const).map((value) => <label key={value}>
          <input type="radio" name="format" checked={preferences.format === value} onChange={() => updatePreference("format", value)} /> {value.toUpperCase()}
        </label>)}
      </div>

      <section className="compact-settings">
        <label><span>{t("processingMethod")}</span><select value="MDX-Net" disabled><option>MDX-Net</option></select></label>
        <div className="min-w-0">
          <div className="mb-1 flex h-[14px] items-center justify-center gap-1 text-[10px] tracking-wide text-cyan-400">
            <label htmlFor="segment-size-select">{t("chunkSize")}</label>
            <span className="group relative inline-flex">
              <button
                type="button"
                aria-label={t("memoryEstimate")}
                aria-describedby="segment-memory-tooltip"
                className="inline-flex h-3.5 w-3.5 items-center justify-center rounded-full border border-slate-500 text-[9px] leading-none text-slate-400 hover:border-cyan-400 hover:text-cyan-300 focus-visible:outline focus-visible:outline-1 focus-visible:outline-cyan-400"
              >
                i
                <span
                  id="segment-memory-tooltip"
                  role="tooltip"
                  className="pointer-events-none invisible absolute bottom-full right-0 z-50 mb-2 w-64 rounded border border-cyan-900 bg-[#0c1423] px-3 py-2 text-left text-xs font-normal normal-case leading-relaxed tracking-normal text-slate-200 opacity-0 shadow-xl transition-opacity group-hover:visible group-hover:opacity-100 group-focus-within:visible group-focus-within:opacity-100"
                >
                  {memoryTooltip}
                </span>
              </button>
            </span>
          </div>
          <select
            id="segment-size-select"
            value={preferences.segmentSize}
            onChange={(e) => updatePreference("segmentSize", Number(e.target.value))}
          >
            {[128, 256, 384, 512, 768, 1024].map((n) => <option key={n} value={n}>{n}</option>)}
          </select>
        </div>
        <label><span>{t("overlapLabel")}</span><select value={preferences.overlap} onChange={(e) => updatePreference("overlap", Number(e.target.value))}>
          <option value={0}>0</option><option value={0.25}>0.25</option><option value={0.5}>0.50</option><option value={0.75}>0.75</option>
        </select></label>
      </section>

          <section className="compact-output-settings">
        <span className="compact-output-title">{t("outputOrganization")}</span>
        <label><span>{t("filenameTemplate")}</span><input value={preferences.filenameTemplate} onChange={(event) => updatePreference("filenameTemplate", event.target.value)} placeholder="{name}" /></label>
        <label className="compact-checkbox"><input type="checkbox" checked={preferences.separateJobFolder} onChange={(event) => updatePreference("separateJobFolder", event.target.checked)} /> {t("separateJobFolder")}</label>
      </section>
      <section className="compact-output-settings">
        <span className="compact-output-title">{t("workflowStages")}</span>
        <label><span>{t("secondaryModel")}</span><select value={secondaryModelId} onChange={(event) => setSecondaryModelId(event.target.value)}><option value="">{t("noSecondaryModel")}</option>{readyMdxModels.filter((model) => model.id !== preferences.modelId).map((model) => <option key={model.id} value={model.id}>{model.display_name}</option>)}</select></label>
        <label><span>{t("inputStem")}</span><select value={secondaryStem} onChange={(event) => setSecondaryStem(event.target.value)}><option disabled value="">{t("noSecondaryModel")}</option>{(secondaryCapabilities.length > 0 ? secondaryCapabilities : ["Vocals", "Instrumental"]).map((stem) => <option key={stem}>{stem}</option>)}</select></label>
        <label><span>{t("outputStem")}</span><input value={secondaryOutputStem} onChange={(event) => setSecondaryOutputStem(event.target.value)} /></label>
      </section>

      <section className="compact-model-options">
        <div className="model-choice">
          <label htmlFor="model-select">{t("modelLabel")}</label>
          <div className="model-select-row">
            <select id="model-select" value={preferences.modelId} onChange={(e) => updatePreference("modelId", e.target.value)}>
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
          {useGpu && (
            <label>
              <input type="checkbox" checked={cpuFallback} onChange={(e) => setCpuFallback(e.target.checked)} /> CPU fallback
            </label>
          )}
          {selectedModel?.arch === "demucs" ? (
            <span className="text-xs text-slate-400">{t("demucsExportsAll")}</span>
          ) : <>
            <label><input type="checkbox" checked={vocalsOnly} onChange={(e) => { setVocalsOnly(e.target.checked); if (e.target.checked) setInstrumentalOnly(false); }} /> {t("vocalsOnly")}</label>
            <label><input type="checkbox" checked={instrumentalOnly} onChange={(e) => { setInstrumentalOnly(e.target.checked); if (e.target.checked) setVocalsOnly(false); }} /> {t("instrumentalOnly")}</label>
          </>}
          <label><input type="checkbox" checked={sampleMode} onChange={(e) => setSampleMode(e.target.checked)} /> {t("sampleMode")}</label>
        </div>
        <div className="saved-settings">
          <label htmlFor="saved-settings">{t("savedSettings")}</label>
          <select id="saved-settings" value={selectedPresetId} onChange={(event) => selectPreset(event.target.value)}>
            <option value="">{t("chooseOption")}</option>
            {presets.map((preset) => <option key={preset.id} value={preset.id}>{preset.name}</option>)}
          </select>
          <div className="preset-actions">
            <input
              aria-label={t("presetName")}
              placeholder={t("presetName")}
              value={presetName}
              onChange={(event) => setPresetName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") savePreset();
              }}
            />
            <button type="button" onClick={savePreset} disabled={!presetName.trim()}>{t("savePreset")}</button>
            <button type="button" onClick={deleteSelectedPreset} disabled={!selectedPresetId}>{t("deletePreset")}</button>
          </div>
        </div>
      </section>

      {preferences.format === "mp3" && <div className="bitrate-row"><label>{t("mp3Quality")}</label><select value={preferences.bitrate} onChange={(e) => updatePreference("bitrate", Number(e.target.value))}>{[128, 192, 256, 320].map((n) => <option key={n}>{n}</option>)}</select> kbps</div>}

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
              <button onClick={() => { setSection("about"); setMenuAnchor(null); }}>{t("menuAbout")}</button>
            </nav>
          </>}
        </div>
        <button className="start-button" onClick={start} disabled={busy || inputPaths.length === 0 || !preferences.outputDir || !preferences.modelId}>
          {busy ? t("processing") : sampleMode ? t("previewThirtySeconds") : t("startProcessing")}
        </button>
        <button className="utility-button" onClick={() => setSection("queue")} title={t("viewQueue")} aria-label={t("viewQueue")}>■</button>
      </div>

      {error && <div className="compact-error">{error}</div>}
      {storageError && <div role="alert" className="compact-error">{t("settingsStorageError")} {storageError}</div>}
      {lastJob && <button className="job-status" onClick={() => setSection("queue")}>
        <span>{lastJob.stage || lastJob.status} · {Math.round(lastJob.fraction * 100)}%</span>
        <span className="job-progress"><i style={{ width: `${lastJob.fraction * 100}%` }} /></span>
        {lastJob.error && <span className="text-red-400">{lastJob.error}</span>}
        {lastJob.outputs.map((output, i) => <span key={i}>{output.stem}: {output.path}</span>)}
      </button>}
      {lastJob && lastJob.outputs.length > 0 && <ResultsStudio tracks={lastJob.outputs.map((output) => ({ stem: output.stem, path: output.path }))} />}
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
        >Mario R · @marrionesa</a> · v{packageInfo.version}
      </footer>
    </div>
  );
}
