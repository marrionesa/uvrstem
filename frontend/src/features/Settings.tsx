import { useAppStore } from "../stores/appStore";

export default function Settings() {
  const models = useAppStore((s) => s.models);
  const providers = useAppStore((s) => s.providers);

  return (
    <div className="max-w-3xl space-y-5">
      <header>
        <h1 className="text-2xl font-semibold">Settings</h1>
        <p className="text-slate-400 text-sm mt-1">
          Engine-level defaults shown; persisted user settings arrive with the settings storage milestone.
        </p>
      </header>

      <div className="card space-y-3">
        <div className="label">Engine defaults (this build)</div>
        <dl className="text-sm grid grid-cols-2 gap-y-2">
          <dt className="text-slate-500">Working sample rate</dt>
          <dd className="text-slate-300 font-mono">44100 Hz (MDX processing rate)</dd>
          <dt className="text-slate-500">Default segment size</dt>
          <dd className="text-slate-300 font-mono">256 (MDX chunk = hop × (seg−1))</dd>
          <dt className="text-slate-500">Default overlap</dt>
          <dd className="text-slate-300 font-mono">0.25</dd>
          <dt className="text-slate-500">Default export</dt>
          <dd className="text-slate-300 font-mono">WAV 32-bit float</dd>
          <dt className="text-slate-500">Model catalog</dt>
          <dd className="text-slate-300 font-mono break-all">app_data/model_catalog.json</dd>
        </dl>
      </div>

      <div className="card">
        <div className="label">Build capabilities</div>
        <div className="text-sm text-slate-400">
          Providers: {providers.map((p) => `${p.name}${p.available ? " ✓" : " ✗"}`).join(", ") || "not queried"}
        </div>
        <div className="text-xs text-slate-600 mt-1">
          {models.filter((m) => m.status === "ready").length} of {models.length} models ready for inference.
        </div>
      </div>
    </div>
  );
}
