import { useEffect, useMemo, useState } from "react";
import { useAppStore } from "../stores/appStore";
import { api, DownloadableModel, ModelDownloadProgress, openExternalUrl, pickFile } from "../services/tauri";
import { useI18n } from "../i18n";

const ARCH_INFO: Record<string, string> = {
  mdx: "MDX-Net ONNX — runs natively via ONNX Runtime",
  mdxc: "MDX23C/MDXC — imports the validated 128-frame ONNX network",
  vr: "VR architecture — requires .pth→ONNX conversion (planned)",
  demucs: "Demucs v3/v4 — requires checkpoint conversion (planned)",
};

export default function ModelManager() {
  const models = useAppStore((s) => s.models);
  const importModel = useAppStore((s) => s.importModel);
  const removeModel = useAppStore((s) => s.removeModel);
  const { t } = useI18n();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [available, setAvailable] = useState<DownloadableModel[]>([]);
  const [downloads, setDownloads] = useState<Record<string, ModelDownloadProgress>>({});
  const [activeDownloadId, setActiveDownloadId] = useState<string | null>(null);
  const [progressListenerReady, setProgressListenerReady] = useState(false);
  const [query, setQuery] = useState("");
  const [archFilter, setArchFilter] = useState("all");
  const [downloadFilter, setDownloadFilter] = useState("all");
  const [sort, setSort] = useState("name");

  const filteredAvailable = useMemo(() => available
    .filter((model) => {
      const installed = models.some((entry) => entry.notes === `catalog_id:${model.id}`);
      return model.display_name.toLowerCase().includes(query.toLowerCase())
        && (archFilter === "all" || model.arch === archFilter)
        && (downloadFilter === "all" || (downloadFilter === "downloaded" ? installed : !installed));
    })
    .sort((left, right) => sort === "size"
      ? left.expected_size_bytes - right.expected_size_bytes
      : left.display_name.localeCompare(right.display_name)),
  [available, models, query, archFilter, downloadFilter, sort]);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    api.listenModelDownloadProgress((p) => setDownloads((old) => ({ ...old, [p.model_id]: p })))
      .then((fn) => {
        if (cancelled) fn();
        else {
          unlisten = fn;
          setProgressListenerReady(true);
        }
      })
      .catch((e) => {
        if (!cancelled) setError(`${t("downloadProgressError")} ${String(e)}`);
      });
    api.listDownloadableModels().then(setAvailable).catch((e) => setError(String(e)));
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [t]);

  async function onDownload(id: string) {
    setError("");
    setBusy(true);
    setActiveDownloadId(id);
    setDownloads((old) => ({
      ...old,
      [id]: { model_id: id, downloaded_bytes: 0, total_bytes: null },
    }));
    try {
      await api.downloadModel(id);
      await useAppStore.getState().loadModels();
    } catch (e) {
      setError(String(e));
    } finally {
      setDownloads((old) => { const next = { ...old }; delete next[id]; return next; });
      setActiveDownloadId(null);
      setBusy(false);
    }
  }

  async function onImport() {
    setError("");
    setBusy(true);
    try {
    const p = await pickFile(t("importModel"), ["onnx", "pth", "chpt", "ckpt"]);
      if (!p) return;
      await importModel(p);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  function fmtSize(bytes: number): string {
    if (bytes > 1 << 30) return `${(bytes / (1 << 30)).toFixed(1)} GiB`;
    if (bytes > 1 << 20) return `${(bytes / (1 << 20)).toFixed(1)} MiB`;
    return `${(bytes / 1024).toFixed(0)} KiB`;
  }

  return (
    <div className="max-w-5xl space-y-5">
      <header className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-semibold">{t("modelManager")}</h1>
          <p className="text-slate-400 text-sm mt-1">
            {t("modelDescription")}
          </p>
        </div>
        <button className="btn btn-primary" onClick={onImport} disabled={busy}>
          {busy ? activeDownloadId ? t("downloading") : t("importing") : t("importModel")}
        </button>
      </header>

      {error && (
        <div className="text-sm text-red-400 bg-red-400/10 border border-red-400/30 rounded-md px-3 py-2">
          {error}
        </div>
      )}

      <section className="space-y-3">
        <h2 className="text-lg font-semibold">{t("availableModels")}</h2>
        <div className="grid gap-2 md:grid-cols-4">
          <input className="input" value={query} onChange={(event) => setQuery(event.target.value)} placeholder={t("searchModels")} />
          <select className="input" value={archFilter} onChange={(event) => setArchFilter(event.target.value)}>
            <option value="all">{t("allArchitectures")}</option><option value="mdx">MDX</option><option value="mdxc">MDXC</option><option value="vr">VR</option><option value="demucs">Demucs</option>
          </select>
          <select className="input" value={downloadFilter} onChange={(event) => setDownloadFilter(event.target.value)}>
            <option value="all">{t("allDownloadStates")}</option><option value="downloaded">{t("downloaded")}</option><option value="available">{t("notDownloaded")}</option>
          </select>
          <select className="input" value={sort} onChange={(event) => setSort(event.target.value)}>
            <option value="name">{t("sortByName")}</option><option value="size">{t("sortBySize")}</option>
          </select>
        </div>
        <div className="grid gap-3 md:grid-cols-2">
          {filteredAvailable.map((model) => {
            const installedModel = models.find((m) => m.notes === `catalog_id:${model.id}`);
            const installed = Boolean(installedModel);
            const progress = downloads[model.id];
            const percent = progress?.total_bytes ? Math.min(100, Math.round(progress.downloaded_bytes / progress.total_bytes * 100)) : null;
            const isDownloading = activeDownloadId === model.id;
            return <article key={model.id} className="card flex items-center justify-between gap-4">
              <div>
                <h3 className="font-medium">{model.display_name}</h3>
                <p className="text-sm text-slate-400 mt-1">{model.intended_use}</p>
                <p className="text-xs text-slate-500 mt-1">
                  {model.arch.toUpperCase()} · {model.primary_stem} · {t("expectedSize")}: {fmtSize(model.expected_size_bytes)}
                  {model.requires_conversion ? " · conversion required" : model.artifact_kind !== "single_file" ? ` · ${model.artifact_kind}` : ""}
                </p>
                <div className="mt-2 flex flex-wrap gap-1">
                  <span className="rounded border border-slate-700 px-1.5 py-0.5 text-[10px] text-slate-300">
                    {installed ? t("downloaded") : t("notDownloaded")}
                  </span>
                  {installedModel && <span className={`rounded border px-1.5 py-0.5 text-[10px] ${installedModel.integrity === "verified" ? "border-emerald-700 text-emerald-300" : "border-amber-700 text-amber-300"}`}>
                    {installedModel.integrity === "verified" ? t("integrityVerified") : t("integrityUnverified")}
                  </span>}
                  <span className="rounded border border-slate-700 px-1.5 py-0.5 text-[10px] text-slate-300">
                    {model.parameter_compatible ? t("parameterCompatible") : t("notParameterCompatible")}
                  </span>
                  <span className="rounded border border-slate-700 px-1.5 py-0.5 text-[10px] text-slate-300">
                    {model.runtime_tested ? t("runtimeTested") : t("notRuntimeTested")}
                  </span>
                  <span className="rounded border border-slate-700 px-1.5 py-0.5 text-[10px] text-slate-300">
                    {model.quality_evaluated ? t("qualityEvaluated") : t("notQualityEvaluated")}
                  </span>
                </div>
                <details className="mt-2 text-xs text-slate-500">
                  <summary className="cursor-pointer hover:text-slate-300">{t("provenanceDetails")}</summary>
                  <div className="mt-2 space-y-1">
                    <p>
                      {t("upstreamSource")}:{" "}
                      <a
                        href={model.source_url}
                        className="text-cyan-400 hover:underline"
                        onClick={(event) => {
                          event.preventDefault();
                          void openExternalUrl(model.source_url).catch((cause) => setError(String(cause)));
                        }}
                      >
                        {t("viewSource")}
                      </a>
                    </p>
                    <p>{t("licenseNotes")}: {model.license}</p>
                    <p>{model.usage_notes}</p>
                    <p>
                      {model.trusted_sha256
                        ? `${t("publisherChecksum")}: ${model.trusted_sha256}`
                        : t("noPublisherChecksum")}
                    </p>
                  </div>
                </details>
                {isDownloading && progress && <div className="mt-3 w-full max-w-sm" aria-live="polite">
                  <div
                    className="h-2 rounded-full bg-surface-700 overflow-hidden"
                    role="progressbar"
                    aria-label={`Descargando ${model.display_name}`}
                    aria-valuemin={0}
                    aria-valuemax={100}
                    {...(percent === null ? {} : { "aria-valuenow": percent })}
                  >
                    <div
                      className={`h-full rounded-full bg-cyan-400 transition-[width] duration-200 ${percent === null ? "animate-pulse" : ""}`}
                      style={{ width: `${percent ?? 35}%` }}
                    />
                  </div>
                  <p className="text-xs text-slate-400 mt-1">
                    {percent === null
                      ? progress.downloaded_bytes > 0
                        ? `${t("downloading")} · ${fmtSize(progress.downloaded_bytes)} ${t("received")}`
                        : t("connecting")
                      : `${percent}% · ${fmtSize(progress.downloaded_bytes)} de ${fmtSize(progress.total_bytes!)}`}
                  </p>
                </div>}
              </div>
              <button className="btn btn-primary shrink-0" onClick={() => onDownload(model.id)} disabled={busy || installed || !progressListenerReady}>
                {installed ? t("installed") : isDownloading ? t("downloading") : t("download")}
              </button>
            </article>;
          })}
        </div>
      </section>

      <div className="border-t border-surface-700 pt-4 flex items-center justify-between">
        <h2 className="text-lg font-semibold">{t("installedModels")}</h2>
        <button className="btn" onClick={onImport} disabled={busy}>{busy ? activeDownloadId ? t("downloading") : t("importing") : t("importModel")}</button>
      </div>

      <div className="text-xs text-slate-500 grid grid-cols-2 gap-2">
        {Object.entries(ARCH_INFO).map(([k, v]) => (
          <div key={k} className="flex gap-2">
            <span className="font-mono text-slate-400 w-16 shrink-0">{k}</span>
            <span>{v}</span>
          </div>
        ))}
      </div>

      {models.length === 0 ? (
        <div className="card text-center text-slate-500 py-10 text-sm">
          {t("noModels")}
        </div>
      ) : (
        <div className="card overflow-x-auto p-0">
          <table className="w-full text-sm">
            <thead>
              <tr className="text-left text-xs text-slate-500 border-b border-surface-700">
                <th className="px-4 py-2">{t("modelName")}</th>
                <th className="px-4 py-2">{t("architecture")}</th>
                <th className="px-4 py-2">{t("size")}</th>
                <th className="px-4 py-2">{t("primaryStem")}</th>
                <th className="px-4 py-2">{t("status")}</th>
                <th className="px-4 py-2">SHA-256</th>
                <th className="px-4 py-2"></th>
              </tr>
            </thead>
            <tbody>
              {models.map((m) => (
                <tr key={m.id} className="border-b border-surface-800 hover:bg-surface-800/50">
                  <td className="px-4 py-2 font-medium">{m.display_name}</td>
                  <td className="px-4 py-2 font-mono text-xs text-slate-400">{m.arch}</td>
                  <td className="px-4 py-2 text-slate-400">{fmtSize(m.size_bytes)}</td>
                  <td className="px-4 py-2 text-slate-400">{m.primary_stem}</td>
                  <td className="px-4 py-2">
                    <span
                      className={`text-xs px-2 py-0.5 rounded-full ${
                        m.status === "ready"
                          ? "bg-emerald-400/15 text-emerald-300"
                          : m.status === "needs_conversion"
                          ? "bg-amber-400/15 text-amber-300"
                          : "bg-red-400/15 text-red-300"
                      }`}
                    >
                      {m.status.replace("_", " ")}
                    </span>
                  <span className={`text-xs px-2 py-0.5 rounded-full ${m.validation === "compatible" ? "bg-emerald-400/15 text-emerald-300" : m.validation === "incompatible" ? "bg-red-400/15 text-red-300" : "bg-slate-400/15 text-slate-300"}`}>
                    {m.validation.replace("_", " ")}
                  </span>
                  </td>
                  <td className="px-4 py-2 font-mono text-[10px] text-slate-500">
                    {m.sha256?.slice(0, 12)}…
                  </td>
                  <td className="px-4 py-2 text-right">
                    <button
                      className="text-xs text-cyan-400 hover:text-cyan-300 mr-3"
                      onClick={async () => { setBusy(true); try { await api.validateModel(m.id); await useAppStore.getState().loadModels(); } catch (e) { setError(String(e)); } finally { setBusy(false); } }}
                    >
                      {t("validateModel")}
                    </button>
                    <button
                      className="text-xs text-red-400 hover:text-red-300"
                      onClick={() => removeModel(m.id)}
                    >
                      {t("remove")}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
