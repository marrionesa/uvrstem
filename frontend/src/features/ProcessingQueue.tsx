import { useAppStore } from "../stores/appStore";

export default function ProcessingQueue() {
  const jobs = useAppStore((s) => s.jobs);
  const history = useAppStore((s) => s.history);
  const entries = Object.values(jobs).sort((a, b) => b.jobId - a.jobId);

  return (
    <div className="max-w-5xl space-y-5">
      <header>
        <h1 className="text-2xl font-semibold">Processing Queue</h1>
        <p className="text-slate-400 text-sm mt-1">
          Native job queue with cancellation. Each job runs in a dedicated worker thread.
        </p>
      </header>

      {entries.length === 0 ? (
        <div className="card text-center text-slate-500 py-10 text-sm">
          No jobs in this session yet. Start one from the Separation workspace.
        </div>
      ) : (
        <div className="space-y-3">
          {entries.map((j) => (
            <div key={j.jobId} className="card">
              <div className="flex items-center justify-between mb-2">
                <div className="text-sm font-medium">Job #{j.jobId}</div>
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
                  {j.status}
                </span>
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
              {j.outputs.length > 0 && (
                <ul className="text-xs font-mono text-slate-500 mt-2 space-y-0.5">
                  {j.outputs.map((o, i) => (
                    <li key={i}>
                      {o.stem} → {o.path}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          ))}
        </div>
      )}

      {history.length > 0 && (
        <div className="card">
          <div className="label">Output history</div>
          <ul className="text-xs font-mono space-y-1 mt-2">
            {history.map((h, i) => (
              <li key={i} className="text-slate-400">
                <span className="text-slate-600">{h.at}</span> job#{h.jobId} {h.stem} → {h.path}
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
