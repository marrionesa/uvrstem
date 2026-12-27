import { useState } from "react";
import { useAppStore } from "../stores/appStore";
import WaveformPlayer from "../components/WaveformPlayer";
import { useI18n } from "../i18n";

export default function ProcessingQueue() {
  const jobs = useAppStore((s) => s.jobs);
  const jobRequests = useAppStore((s) => s.jobRequests);
  const history = useAppStore((s) => s.history);
  const { t } = useI18n();
  const cancelJob = useAppStore((s) => s.cancelJob);
  const retryJob = useAppStore((s) => s.retryJob);
  const [actionError, setActionError] = useState("");
  const [retryingJobId, setRetryingJobId] = useState<number | null>(null);
  const entries = Object.values(jobs).sort((a, b) => b.jobId - a.jobId);

  async function onCancel(jobId: number) {
    setActionError("");
    try {
      await cancelJob(jobId);
    } catch (e) {
      setActionError(`${t("cancelError")} ${String(e)}`);
    }
  }

  async function onRetry(jobId: number) {
    setActionError("");
    setRetryingJobId(jobId);
    try {
      await retryJob(jobId);
    } catch (e) {
      setActionError(`${t("retryError")} ${String(e)}`);
    } finally {
      setRetryingJobId(null);
    }
  }

  return (
    <div className="max-w-5xl space-y-5">
      <header>
        <h1 className="text-2xl font-semibold">{t("queue")}</h1>
        <p className="text-slate-400 text-sm mt-1">
          {t("queueDescription")}
        </p>
      </header>

      {actionError && <div className="text-xs text-red-400">{actionError}</div>}

      {entries.length === 0 ? (
        <div className="card text-center text-slate-500 py-10 text-sm">
          {t("noJobs")}
        </div>
      ) : (
        <div className="space-y-3">
          {entries.map((j) => (
            <div key={j.jobId} className="card">
              <div className="flex items-center justify-between mb-2">
                <div className="text-sm font-medium">{t("job")} #{j.jobId}</div>
                <span
                  className={`text-xs px-2 py-0.5 rounded-full ${
                    j.status === "completed"
                      ? "bg-emerald-400/15 text-emerald-300"
                      : j.status === "running"
                      ? "bg-accent-teal/15 text-accent-teal"
                      : j.status === "failed"
                      ? "bg-red-400/15 text-red-300"
                      : j.status === "cancelled"
                      ? "bg-slate-400/15 text-slate-400"
                      : "bg-surface-600 text-slate-300"
                  }`}
                >
                  {t(j.status === "running" ? "statusRunning" : j.status === "completed" ? "statusCompleted" : j.status === "failed" ? "statusFailed" : j.status === "cancelled" ? "statusCancelled" : "statusQueued")}
                </span>
              </div>
              {jobRequests[j.jobId]?.inputPath && (
                <div className="mb-2 truncate text-xs text-slate-500" title={jobRequests[j.jobId].inputPath}>
                  {jobRequests[j.jobId].inputPath.split(/[\\/]/).pop()}
                </div>
              )}
              <div className="flex gap-2">
                {(j.status === "queued" || j.status === "running") && (
                <button className="btn mt-3 border border-cyan-900/70 text-slate-200 hover:border-cyan-400" onClick={() => onCancel(j.jobId)}>
                  {t("cancelJob")}
                </button>
                )}
                {(j.status === "failed" || j.status === "cancelled") && jobRequests[j.jobId] && (
                  <button
                    className="btn mt-3 border border-cyan-900/70 text-slate-200 hover:border-cyan-400"
                    onClick={() => onRetry(j.jobId)}
                    disabled={retryingJobId === j.jobId}
                  >
                    {retryingJobId === j.jobId ? t("processing") : t("retryJob")}
                  </button>
                )}
              </div>
              <div className="flex justify-between text-xs text-slate-400 mb-1">
                <span>{j.stage || "—"}</span>
                <span>{Math.round(j.fraction * 100)}%</span>
              </div>
              <div className="h-2 bg-surface-700 rounded overflow-hidden">
                <div
                  className={`h-full transition-all ${
                    j.status === "failed" ? "bg-red-400" : "bg-accent-teal"
                  }`}
                  style={{ width: `${j.fraction * 100}%` }}
                />
              </div>
              {j.error && <div className="text-xs text-red-400 mt-2">{j.error}</div>}
              {j.provider && (
                <div className="text-xs text-slate-400 mt-2">
                  Provider: <span className="font-mono text-slate-300">{j.provider.active}</span>
                  {j.provider.fallbackUsed && <span className="ml-2 text-amber-300">CPU fallback</span>}
                  {j.provider.detail && <span className="block text-slate-500 mt-1">{j.provider.detail}</span>}
                </div>
              )}
              {j.outputs.length > 0 && (
                <ul className="text-xs font-mono text-slate-500 mt-2 space-y-0.5">
                  {j.outputs.map((o, i) => (
                    <li key={i}>
                      {o.stem} → {o.path}
                    </li>
                  ))}
                </ul>
              )}
              {j.outputs.map((output) => (
                <WaveformPlayer
                  key={output.path}
                  filePath={output.path}
                  title={`${output.stem}: ${output.path.split(/[\\/]/).pop() ?? output.path}`}
                  collapsed
                />
              ))}
            </div>
          ))}
        </div>
      )}

      {history.length > 0 && (
        <div className="card">
          <div className="label">{t("history")}</div>
          <ul className="text-xs font-mono space-y-1 mt-2">
            {history.map((h, i) => (
              <li key={i} className="text-slate-400">
                <span className="text-slate-600">{h.at}</span> {t("job")}#{h.jobId} {h.stem} → {h.path}
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
