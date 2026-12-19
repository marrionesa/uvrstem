import { useEffect } from "react";
import { useAppStore } from "./stores/appStore";
import SeparationWorkspace from "./features/SeparationWorkspace";
import ModelManager from "./features/ModelManager";
import ProcessingQueue from "./features/ProcessingQueue";
import AudioTools from "./features/AudioTools";
import HardwareMonitor from "./features/HardwareMonitor";
import Settings from "./features/Settings";
import About from "./features/About";
import { useI18n } from "./i18n";

const SECTIONS: Record<string, () => JSX.Element> = {
  overview: SeparationWorkspace,
  separation: SeparationWorkspace,
  models: ModelManager,
  queue: ProcessingQueue,
  tools: AudioTools,
  hardware: HardwareMonitor,
  settings: Settings,
  about: About,
};

export default function App() {
  const section = useAppStore((s) => s.section);
  const setSection = useAppStore((s) => s.setSection);
  const startEventStream = useAppStore((s) => s.startEventStream);
  const loadProviders = useAppStore((s) => s.loadProviders);
  const loadModels = useAppStore((s) => s.loadModels);
  const { t } = useI18n();

  useEffect(() => {
    startEventStream();
    loadProviders();
    loadModels();
  }, [startEventStream, loadProviders, loadModels]);

  const Section = SECTIONS[section] ?? SeparationWorkspace;
  const isMainScreen = section === "overview" || section === "separation";

  return (
    <div className="h-full overflow-x-hidden overflow-y-auto">
      <main className={isMainScreen ? "min-h-full min-w-0 p-3 md:p-4" : "min-h-full min-w-0 p-4 md:p-6"}>
        {section !== "overview" && section !== "separation" && (
          <div className="mx-auto mb-4 flex max-w-5xl items-center gap-3 border-b border-surface-700 pb-3">
            <button
              className="btn border border-cyan-900/70 text-slate-200 hover:border-cyan-400"
              onClick={() => setSection("separation")}
            >
              {t("back")}
            </button>
            <button
              className="text-sm font-semibold tracking-tight text-slate-300 hover:text-white"
              onClick={() => setSection("separation")}
              aria-label={t("goHome")}
            >
              UVR <span className="text-accent-teal">Stem</span>
            </button>
          </div>
        )}
        <Section />
      </main>
    </div>
  );
}
