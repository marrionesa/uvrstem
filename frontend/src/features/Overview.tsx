import { useAppStore } from "../stores/appStore";

export default function Overview() {
  const providers = useAppStore((s) => s.providers);
  const models = useAppStore((s) => s.models);
  const jobs = useAppStore((s) => s.jobs);
  const setSection = useAppStore((s) => s.setSection);
  const history = useAppStore((s) => s.history);

  const running = Object.values(jobs).filter((j) => j.status === "running");
  const completed = Object.values(jobs).filter((j) => j.status === "completed");
  const cpuProvider = providers.find((p) => p.kind === "cpu");
  const gpuProvider = providers.find((p) => p.kind === "cuda");

  return (
    <div className="max-w-5xl space-y-6">
      <header>
        <h1 className="text-2xl font-semibold">Welcome to UVR Stem</h1>
        <p className="text-slate-400 mt-1 text-sm">
          Separación de voces e instrumentos con inferencia ONNX. Todo el procesamiento se
          ejecuta localmente en este dispositivo.
        </p>
      </header>

      <div className="grid grid-cols-3 gap-4">
        <div className="card">
          <div className="label">Compute</div>
          <div className="text-sm">
            CPU: <span className="text-accent-teal">available</span>
            {cpuProvider?.detail && <span className="text-slate-500"> · {cpuProvider.detail}</span>}
          </div>
          <div className="text-sm mt-1">
            CUDA:{" "}
            {gpuProvider?.available ? (
              <span className="text-accent-teal">available</span>
            ) : (
              <span className="text-slate-500">not in this build ({gpuProvider?.detail ?? "cpu-only"})</span>
            )}
          </div>
        </div>
        <div className="card">
          <div className="label">Model catalog</div>
          <div className="text-2xl font-semibold">{models.length}</div>
          <div className="text-xs text-slate-500">
            {models.filter((m) => m.status === "ready").length} ready for inference
          </div>
        </div>
        <div className="card">
          <div className="label">Jobs</div>
          <div className="text-2xl font-semibold">{running.length}</div>
          <div className="text-xs text-slate-500">running · {completed.length} completed</div>
        </div>
      </div>

      <div className="card">
        <div className="label">Quick start</div>
        <div className="flex gap-3 mt-2">
          <button className="btn btn-primary" onClick={() => setSection("models")}>
            1. Import a model
          </button>
          <button className="btn btn-primary" onClick={() => setSection("separation")}>
            2. Separate a track
          </button>
          <button className="btn" onClick={() => setSection("queue")}>
            3. Monitor progress
          </button>
        </div>
      </div>

      {history.length > 0 && (
        <div className="card">
          <div className="label">Recent outputs</div>
          <ul className="text-xs font-mono space-y-1 mt-2">
            {history.slice(0, 8).map((h, i) => (
              <li key={i} className="text-slate-400">
                <span className="text-slate-600">{h.at}</span> {h.stem} → {h.path}
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
