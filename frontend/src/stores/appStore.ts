import { create } from "zustand";
import { api, JobEvent, ModelEntry, ProviderInfo, SubmitJobArgs } from "../services/tauri";

export interface QueueItem {
  jobId: number;
  stage: string;
  fraction: number;
  status: "queued" | "running" | "completed" | "failed" | "cancelled";
  error?: string;
  outputs: { stem: string; path: string }[];
  provider?: {
    requested: string;
    active: string;
    fallbackUsed: boolean;
    detail: string;
  };
}

export type AppLanguage = "es" | "en";

function readStoredLanguage(): string | null {
  try {
    return window.localStorage.getItem("uvr-stem-language");
  } catch {
    return null;
  }
}

const storedLanguage = readStoredLanguage();
const initialLanguage: AppLanguage = storedLanguage === "en" ? "en" : "es";

interface AppState {
  language: AppLanguage;
  setLanguage: (language: AppLanguage) => void;
  // Navigation
  section:
    | "overview"
    | "separation"
    | "models"
    | "queue"
    | "tools"
    | "hardware"
    | "settings"
    | "about";
  setSection: (s: AppState["section"]) => void;

  // Backend status
  providers: ProviderInfo[];
  loadProviders: () => Promise<void>;

  // Models
  models: ModelEntry[];
  loadModels: () => Promise<void>;
  importModel: (path: string, name?: string) => Promise<void>;
  removeModel: (id: string) => Promise<void>;

  // Jobs
  jobs: Record<number, QueueItem>;
  jobRequests: Record<number, SubmitJobArgs>;
  submitJob: (request: SubmitJobArgs) => Promise<number>;
  retryJob: (jobId: number) => Promise<void>;
  startEventStream: () => Promise<void>;
  eventsBound: boolean;
  cancelJob: (jobId: number) => Promise<void>;

  // History of completed outputs
  history: { jobId: number; stem: string; path: string; at: string }[];
}

export const useAppStore = create<AppState>((set, get) => ({
  language: initialLanguage,
  setLanguage: (language) => {
    try { window.localStorage.setItem("uvr-stem-language", language); } catch { /* Storage may be unavailable in restricted webviews. */ }
    set({ language });
  },
  section: "overview",
  setSection: (section) => set({ section }),

  providers: [],
  loadProviders: async () => {
    try {
      const providers = await api.detectProviders();
      set({ providers });
    } catch {
      set({ providers: [] });
    }
  },

  models: [],
  loadModels: async () => {
    try {
      const models = await api.listModels();
      set({ models });
    } catch {
      set({ models: [] });
    }
  },
  importModel: async (path, name) => {
    await api.importModel(path, name);
    await get().loadModels();
  },
  removeModel: async (id) => {
    await api.removeModel(id);
    await get().loadModels();
  },

  jobs: {},
  jobRequests: {},
  eventsBound: false,
  history: [],
  submitJob: async (request) => {
    const jobId = await api.submitJob(request);
    set((state) => ({
      jobRequests: { ...state.jobRequests, [jobId]: request },
    }));
    return jobId;
  },
  retryJob: async (jobId) => {
    const request = get().jobRequests[jobId];
    if (!request) throw new Error("The original job request is no longer available.");
    await get().submitJob(request);
  },
  cancelJob: async (jobId) => {
    await api.cancelJob(jobId);
  },
  startEventStream: async () => {
    if (get().eventsBound) return;
    set({ eventsBound: true });
    await api.listenJobEvents((ev: JobEvent) => {
      const jobs = { ...get().jobs };
      const item =
        jobs[ev.job_id] ??
        ({
          jobId: ev.job_id,
          stage: "",
          fraction: 0,
          status: "queued",
          outputs: [],
        } as QueueItem);
      switch (ev.type) {
        case "started":
          item.status = "running";
          break;
        case "progress":
          item.stage = ev.stage;
          item.fraction = ev.fraction;
          item.status = "running";
          break;
        case "stem_done":
          item.outputs = [
            ...item.outputs,
            { stem: ev.stem, path: ev.path },
          ];
          set({
            history: [
              {
                jobId: ev.job_id,
                stem: ev.stem,
                path: ev.path,
                at: new Date().toLocaleTimeString(),
              },
              ...get().history,
            ],
          });
          break;
        case "provider_selected":
          item.provider = {
            requested: ev.requested,
            active: ev.active,
            fallbackUsed: ev.fallback_used,
            detail: ev.detail,
          };
          break;
        case "completed":
          item.status = "completed";
          item.fraction = 1;
          break;
        case "failed":
          item.status = ev.error === "cancelled" ? "cancelled" : "failed";
          item.error = ev.error;
          break;
      }
      jobs[ev.job_id] = { ...item };
      set({ jobs });
    });
  },
}));
