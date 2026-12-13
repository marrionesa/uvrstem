import { useState } from "react";
import { useAppStore } from "../stores/appStore";
import { api } from "../services/tauri";
import { useI18n } from "../i18n";

export default function Settings() {
  const models = useAppStore((s) => s.models);
  const providers = useAppStore((s) => s.providers);
  const jobs = useAppStore((s) => s.jobs);
  const jobRequests = useAppStore((s) => s.jobRequests);
  const language = useAppStore((s) => s.language);
  const setLanguage = useAppStore((s) => s.setLanguage);
  const { t } = useI18n();
  const [diagnosticMessage, setDiagnosticMessage] = useState("");
  const [copyingDiagnostic, setCopyingDiagnostic] = useState(false);
  const latestFailure = Object.values(jobs)
    .filter((job) => job.status === "failed")
    .sort((left, right) => right.jobId - left.jobId)[0];
  const failedRequest = latestFailure ? jobRequests[latestFailure.jobId] : undefined;
  const diagnosticModelId = failedRequest?.modelId
    ?? models.find((model) => model.status === "ready")?.id
    ?? null;

  async function copyDiagnosticReport() {
    setCopyingDiagnostic(true);
    setDiagnosticMessage("");
    try {
      const report = await api.diagnosticReport({
        modelId: diagnosticModelId,
        errorDetails: latestFailure
          ? `${latestFailure.stage || "processing"}: ${latestFailure.error ?? "unknown error"}`
          : null,
        inputPath: failedRequest?.inputPath ?? null,
        outputDir: failedRequest?.outputDir ?? null,
      });
      await navigator.clipboard.writeText(JSON.stringify(report, null, 2));
      setDiagnosticMessage(t("diagnosticCopied"));
    } catch (cause) {
      setDiagnosticMessage(`${t("diagnosticCopyError")} ${String(cause)}`);
    } finally {
      setCopyingDiagnostic(false);
    }
  }

  return (
    <div className="max-w-3xl space-y-5">
      <header>
        <h1 className="text-2xl font-semibold">{t("settings")}</h1>
        <p className="text-slate-400 text-sm mt-1">{t("languageDescription")}</p>
      </header>

      <div className="card flex flex-wrap items-center justify-between gap-4">
        <div>
          <div className="font-medium">{t("language")}</div>
          <div className="text-sm text-slate-400 mt-1">{t("languageDescription")}</div>
        </div>
        <select
          className="min-w-40"
          aria-label={t("language")}
          value={language}
          onChange={(event) => setLanguage(event.target.value as "es" | "en")}
        >
          <option value="es">{t("spanish")}</option>
          <option value="en">{t("english")}</option>
        </select>
      </div>

      <div className="card space-y-3">
        <div className="label">{t("engineDefaults")}</div>
        <dl className="text-sm grid grid-cols-2 gap-y-2">
          <dt className="text-slate-500">{t("sampleRate")}</dt>
          <dd className="text-slate-300 font-mono">44100 Hz (MDX processing rate)</dd>
          <dt className="text-slate-500">{t("segmentSize")}</dt>
          <dd className="text-slate-300 font-mono">256 (MDX chunk = hop × (seg−1))</dd>
          <dt className="text-slate-500">{t("overlap")}</dt>
          <dd className="text-slate-300 font-mono">0.25</dd>
          <dt className="text-slate-500">{t("defaultExport")}</dt>
          <dd className="text-slate-300 font-mono">WAV 32-bit float</dd>
          <dt className="text-slate-500">{t("modelCatalog")}</dt>
          <dd className="text-slate-300 font-mono break-all">app_data/model_catalog.json</dd>
        </dl>
      </div>

      <div className="card">
        <div className="label">{t("capabilities")}</div>
        <div className="text-sm text-slate-400">
          {t("providers")}: {providers.map((p) => `${p.name}${p.available ? " ✓" : " ✗"}`).join(", ") || t("notQueried")}
        </div>
        <div className="text-xs text-slate-600 mt-1">
          {models.filter((m) => m.status === "ready").length} / {models.length} {t("modelsReady")}.
        </div>
      </div>

      <div className="card space-y-3">
        <div className="label">{t("diagnosticTitle")}</div>
        <p className="text-sm text-slate-400">{t("diagnosticDescription")}</p>
        <p className="text-xs text-slate-500">
          {latestFailure ? `${latestFailure.stage}: ${latestFailure.error}` : t("noRecentJobError")}
        </p>
        <button className="btn" type="button" onClick={copyDiagnosticReport} disabled={copyingDiagnostic}>
          {copyingDiagnostic ? t("processing") : t("copyDiagnosticReport")}
        </button>
        {diagnosticMessage && <div role="status" aria-live="polite" className="text-sm text-slate-300">{diagnosticMessage}</div>}
      </div>
    </div>
  );
}
