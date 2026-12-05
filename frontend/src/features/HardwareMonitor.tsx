import { useEffect, useState } from "react";
import { api, HardwareInfo } from "../services/tauri";

export default function HardwareMonitor() {
  const [info, setInfo] = useState<HardwareInfo | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    let alive = true;
    async function poll() {
      try {
        const data = await api.hardwareInfo();
        if (alive) {
          setInfo(data);
          setError("");
        }
      } catch (e) {
        if (alive) setError(String(e));
      }
    }
    poll();
    const timer = setInterval(poll, 2000);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  }, []);

  if (error) {
    return (
      <div className="max-w-5xl">
        <h1 className="text-2xl font-semibold">Hardware Monitor</h1>
        <div className="text-sm text-red-400 mt-3">{error}</div>
      </div>
    );
  }

  if (!info) {
    return <div className="text-slate-500 text-sm">Reading hardware metrics…</div>;
  }

  const memPct = info.memory.used_percent ?? 0;
  const fmtGb = (bytes: number) => `${(bytes / (1 << 30)).toFixed(1)} GB`;

  return (
    <div className="max-w-5xl space-y-5">
      <header>
        <h1 className="text-2xl font-semibold">Hardware Monitor</h1>
        <p className="text-slate-400 text-sm mt-1">Live metrics via sysinfo (2 s refresh) — real data, not simulated.</p>
      </header>

      <div className="grid grid-cols-2 gap-4">
        <div className="card">
          <div className="label">CPU</div>
          <div className="text-sm text-slate-300">{info.cpu.name || "unknown"}</div>
          <div className="text-xs text-slate-500">{info.cpu.cores} logical cores</div>
          <div className="mt-3 flex items-center gap-2">
            <div className="flex-1 h-2 bg-surface-700 rounded overflow-hidden">
              <div className="h-full bg-accent-teal" style={{ width: `${info.cpu.usage_percent}%` }} />
            </div>
            <span className="text-xs text-slate-400 w-10 text-right">{info.cpu.usage_percent.toFixed(0)}%</span>
          </div>
        </div>

        <div className="card">
          <div className="label">Memory</div>
          <div className="text-sm text-slate-300">
            {fmtGb(info.memory.used_bytes)} / {fmtGb(info.memory.total_bytes)}
          </div>
          <div className="mt-3 flex items-center gap-2">
            <div className="flex-1 h-2 bg-surface-700 rounded overflow-hidden">
              <div className="h-full bg-accent-violet" style={{ width: `${memPct}%` }} />
            </div>
            <span className="text-xs text-slate-400 w-10 text-right">{memPct.toFixed(0)}%</span>
          </div>
        </div>
      </div>

      <div className="card">
        <div className="label">Inference providers</div>
        <div className="space-y-2 mt-2">
          {info.providers.map((p) => (
            <div key={p.name} className="flex items-center gap-3 text-sm">
              <span
                className={`w-2 h-2 rounded-full ${p.available ? "bg-emerald-400" : "bg-slate-600"}`}
              />
              <span className="font-mono text-xs text-slate-300 w-56">{p.name}</span>
              <span className="text-xs text-slate-500">{p.detail}</span>
            </div>
          ))}
        </div>
        <div className="text-[10px] text-slate-600 mt-3">
          GPU memory/usage readouts require the CUDA build (feature "cuda") and appear here once enabled.
        </div>
      </div>
    </div>
  );
}
