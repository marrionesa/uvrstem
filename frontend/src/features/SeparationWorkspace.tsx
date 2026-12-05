import { useState } from "react";
import { useAppStore } from "../stores/appStore";
import { api, openExternalUrl, pickDirectory, pickFile } from "../services/tauri";

const AUDIO_EXTS = ["wav", "mp3", "flac", "ogg", "m4a", "aac", "wma", "aiff", "opus", "webm"];

export default function SeparationWorkspace() {
  const models = useAppStore((s) => s.models);
  const jobs = useAppStore((s) => s.jobs);
  const setSection = useAppStore((s) => s.setSection);
  const [inputPath, setInputPath] = useState("");
  const [outputDir, setOutputDir] = useState("");
  const readyModels = models.filter((m) => m.status === "ready");
  const [modelId, setModelId] = useState("");
  const [segmentSize, setSegmentSize] = useState(256);
  const [overlap, setOverlap] = useState(0.25);
  const [format, setFormat] = useState<"wav" | "flac" | "mp3">("wav");
  const [bitrate, setBitrate] = useState(320);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [lastJobId, setLastJobId] = useState<number | null>(null);
  const [menuAnchor, setMenuAnchor] = useState<"header" | "settings" | null>(null);
  const lastJob = lastJobId === null ? null : jobs[lastJobId];

  async function chooseInput() {
    setError("");
    try {
      const path = await pickFile("Select input audio", AUDIO_EXTS);
      if (path) setInputPath(path);
    } catch (e) {
      setError(`No se pudo abrir el selector de audio: ${String(e)}`);
    }
  }

  async function chooseOutput() {
    setError("");
    try {
      const path = await pickDirectory("Select output folder");
      if (path) setOutputDir(path);
    } catch (e) {
      setError(`No se pudo abrir el selector de carpetas: ${String(e)}`);
    }
  }

  async function start() {
    setError("");
    if (!inputPath) return setError("Selecciona un archivo de audio de entrada.");
    if (!outputDir) return setError("Selecciona la carpeta de destino.");
    if (!modelId) return setError("Selecciona un modelo listo para usar.");
    setBusy(true);
    try {
      const id = await api.submitJob({ inputPath, outputDir, modelId, segmentSize, overlap, exportFormat: format, mp3Bitrate: bitrate });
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
          <button className="more-button" onClick={() => setMenuAnchor((value) => value === "header" ? null : "header")} aria-label="More options">⋮</button>
          {menuAnchor === "header" && <>
            <button className="menu-backdrop" onClick={() => setMenuAnchor(null)} aria-label="Cerrar menú" />
            <nav className="more-menu more-menu--header">
              <button onClick={() => { setSection("models"); setMenuAnchor(null); }}>Modelos y descargas</button>
              <button onClick={() => { setSection("queue"); setMenuAnchor(null); }}>Procesamiento e historial</button>
              <button onClick={() => { setSection("tools"); setMenuAnchor(null); }}>Herramientas de audio</button>
              <button onClick={() => { setSection("hardware"); setMenuAnchor(null); }}>Hardware</button>
              <button onClick={() => { setSection("settings"); setMenuAnchor(null); }}>Ajustes</button>
            </nav>
          </>}
        </div>
      </header>

      </div>

      <section className="compact-file-list">
        <div className="file-row">
          <button className="file-label" onClick={chooseInput}>Seleccionar entrada</button>
          <div className="file-value" title={inputPath}>{inputPath || "Elige un archivo de audio"}</div>
          <button className="browse-button" onClick={chooseInput} aria-label="Buscar archivo">▰</button>
        </div>
        <div className="file-row">
          <button className="file-label" onClick={chooseOutput}>Seleccionar salida</button>
          <div className="file-value" title={outputDir}>{outputDir || "Elige la carpeta de destino"}</div>
          <button className="browse-button" onClick={chooseOutput} aria-label="Buscar carpeta">▰</button>
        </div>
      </section>

      <div className="format-row" role="radiogroup" aria-label="Formato de salida">
        {(["wav", "flac", "mp3"] as const).map((value) => <label key={value}>
          <input type="radio" name="format" checked={format === value} onChange={() => setFormat(value)} /> {value.toUpperCase()}
        </label>)}
      </div>

      <section className="compact-settings">
        <label><span>MÉTODO DE PROCESAMIENTO</span><select value="MDX-Net" disabled><option>MDX-Net</option></select></label>
        <label><span>TAMAÑO DEL SEGMENTO</span><select value={segmentSize} onChange={(e) => setSegmentSize(Number(e.target.value))}>
          {[128, 256, 384, 512, 768, 1024].map((n) => <option key={n} value={n}>{n}</option>)}
        </select></label>
        <label><span>SOLAPAMIENTO</span><select value={overlap} onChange={(e) => setOverlap(Number(e.target.value))}>
          <option value={0}>0</option><option value={0.25}>0.25</option><option value={0.5}>0.50</option><option value={0.75}>0.75</option>
        </select></label>
      </section>

      <section className="compact-model-options">
        <div className="model-choice">
          <label htmlFor="model-select">MODELO MDX-NET</label>
          <div className="model-select-row">
            <select id="model-select" value={modelId} onChange={(e) => setModelId(e.target.value)}>
              <option value="">Seleccionar modelo</option>
              {readyModels.map((model) => <option key={model.id} value={model.id}>{model.display_name}</option>)}
            </select>
            <button title="Descargar modelos" onClick={() => setSection("models")}>＋</button>
          </div>
          {readyModels.length === 0 && <button className="empty-model-hint" onClick={() => setSection("models")}>Descargar un modelo para empezar</button>}
        </div>
        <div className="quick-options">
          <label><input type="checkbox" defaultChecked /> Conversión GPU</label>
          <label><input type="checkbox" /> Solo voces</label>
          <label><input type="checkbox" /> Solo instrumental</label>
          <label><input type="checkbox" /> Modo de prueba (30 s)</label>
        </div>
        <div className="saved-settings">
          <label htmlFor="saved-settings">AJUSTES GUARDADOS</label>
          <select id="saved-settings" defaultValue=""><option value="">Elegir opción</option><option>Predeterminado</option></select>
        </div>
      </section>

      {format === "mp3" && <div className="bitrate-row"><label>Calidad MP3</label><select value={bitrate} onChange={(e) => setBitrate(Number(e.target.value))}>{[128, 192, 256, 320].map((n) => <option key={n}>{n}</option>)}</select> kbps</div>}

      <div className="start-row">
        <div className="settings-anchor">
          <button className="utility-button settings-button" onClick={() => setMenuAnchor((value) => value === "settings" ? null : "settings")} title="Ajustes" aria-label="Ajustes">⚙</button>
          {menuAnchor === "settings" && <>
            <button className="menu-backdrop" onClick={() => setMenuAnchor(null)} aria-label="Cerrar menú" />
            <nav className="more-menu more-menu--settings">
              <button onClick={() => { setSection("models"); setMenuAnchor(null); }}>Modelos y descargas</button>
              <button onClick={() => { setSection("queue"); setMenuAnchor(null); }}>Procesamiento e historial</button>
              <button onClick={() => { setSection("tools"); setMenuAnchor(null); }}>Herramientas de audio</button>
              <button onClick={() => { setSection("hardware"); setMenuAnchor(null); }}>Hardware</button>
              <button onClick={() => { setSection("settings"); setMenuAnchor(null); }}>Ajustes</button>
            </nav>
          </>}
        </div>
        <button className="start-button" onClick={start} disabled={busy || !inputPath || !outputDir || !modelId}>{busy ? "Procesando…" : "Iniciar procesamiento"}</button>
        <button className="utility-button" onClick={() => setSection("queue")} title="Ver cola">■</button>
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
        >Mario R · @marrionesa</a>
      </footer>
    </div>
  );
}
