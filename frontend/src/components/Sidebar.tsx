import { useAppStore } from "../stores/appStore";
import { useI18n } from "../i18n";

const ITEMS = [
  { id: "overview", key: "overview", icon: "⌂" },
  { id: "separation", key: "separation", icon: "◈" },
  { id: "models", key: "models", icon: "⛁" },
  { id: "queue", key: "queue", icon: "≡" },
  { id: "tools", key: "tools", icon: "∿" },
  { id: "hardware", key: "hardware", icon: "⚙" },
  { id: "settings", key: "settingsNav", icon: "⋮" },
] as const;

export default function Sidebar() {
  const section = useAppStore((s) => s.section);
  const setSection = useAppStore((s) => s.setSection);
  const jobs = useAppStore((s) => s.jobs);
  const { t } = useI18n();
  const running = Object.values(jobs).filter((j) => j.status === "running").length;

  return (
    <aside className="w-56 shrink-0 bg-surface-900 border-r border-surface-700 flex flex-col">
      <div className="px-4 py-5 border-b border-surface-700">
        <div className="text-lg font-semibold tracking-tight">
          UVR <span className="text-accent-teal">Stem</span>
        </div>
        <div className="text-[10px] text-slate-500 mt-0.5">native separation engine</div>
      </div>
      <nav className="flex-1 py-2">
        {ITEMS.map((item) => (
          <button
            key={item.id}
            onClick={() => setSection(item.id as never)}
            className={`w-full flex items-center gap-3 px-4 py-2 text-sm transition-colors ${
              section === item.id
                ? "bg-surface-700 text-white border-r-2 border-accent-teal"
                : "text-slate-400 hover:text-slate-200 hover:bg-surface-800"
            }`}
          >
            <span className="w-5 text-center opacity-80">{item.icon}</span>
            {t(item.key)}
            {item.id === "queue" && running > 0 && (
              <span className="ml-auto text-[10px] px-1.5 py-0.5 rounded-full bg-accent-teal/20 text-accent-teal">
                {running}
              </span>
            )}
          </button>
        ))}
      </nav>
      <div className="px-4 py-3 border-t border-surface-700 text-[10px] text-slate-500">
        v0.1.0 · local build · no telemetry
      </div>
    </aside>
  );
}
