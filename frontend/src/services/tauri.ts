// Typed wrappers around the Tauri commands exposed by src-tauri.

// Detect tauri APIs at runtime so the UI can also run in a plain browser for styling work.
declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

const isTauri = (): boolean =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    throw new Error(`Tauri backend not available (command '${cmd}' requires the desktop app)`);
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

async function listen<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
  if (!isTauri()) {
    return () => undefined;
  }
  const { listen } = await import("@tauri-apps/api/event");
  const unlisten = await listen<T>(event, (e) => handler(e.payload));
  return unlisten;
}

export interface ProviderInfo {
  kind: "cpu" | "cuda";
  name: string;
  available: boolean;
  detail: string;
}

export interface ModelEntry {
  id: string;
  display_name: string;
  arch: "mdx" | "mdxc" | "vr" | "demucs";
  file: string;
  sha256: string | null;
  trusted_sha256: string | null;
  size_bytes: number;
  primary_stem: string;
  compatible_cpu: boolean;
  compatible_gpu: boolean;
  status: "ready" | "needs_conversion" | "blocked";
  integrity: "verified" | "unverified" | "mismatch";
  catalog_version: number | null;
  validation: "not_validated" | "compatible" | "incompatible";
  validation_message: string | null;
  stem_capabilities: string[];
  notes: string;
}

export interface DownloadableModel {
  id: string;
  display_name: string;
  arch: ModelEntry["arch"];
  expected_size_bytes: number;
  primary_stem: string;
  intended_use: string;
  source_url: string;
  license: string;
  usage_notes: string;
  trusted_sha256: string | null;
  parameter_compatible: boolean;
  runtime_tested: boolean;
  quality_evaluated: boolean;
  artifact_kind: "single_file" | "external_data" | "checkpoint";
  required_files: string[];
  requires_conversion: boolean;
}

export interface ModelDownloadProgress {
  model_id: string;
  downloaded_bytes: number;
  total_bytes: number | null;
}

export interface HardwareInfo {
  cpu: { name: string; cores: number; usage_percent: number };
  memory: { total_bytes: number; used_bytes: number; used_percent: number };
  providers: ProviderInfo[];
  scheduler?: {
    max_concurrency: number;
    running_jobs: number;
    memory_budget_bytes: number;
    reserved_memory_bytes: number;
    jobs: JobStatus[];
  };
}

export interface DiagnosticReport {
  app_version: string;
  operating_system: string;
  os_version: string | null;
  architecture: string;
  providers: ProviderInfo[];
  model_id: string | null;
  model_sha256: string | null;
  error_details: string | null;
}

export interface AudioWaveform {
  peaks: number[];
  duration_seconds: number;
  sample_rate: number;
}
export interface AudioMetrics {
  peak: number; rms: number; lufs: number; clipped_samples: number; frames: number; sample_rate: number;
}
export interface BatchConversionResult {
  items: Array<{ input: string; output: string | null; error: string | null }>;
  cancelled: boolean;
}
export interface ModelCompatibilityReport {
  model_id: string; architecture: string; file: string; status: string;
  validation: string; validation_message: string | null;
  inputs: string[]; outputs: string[]; unsupported_operators: string[];
  providers: ProviderInfo[]; original_preserved: boolean;
}

export interface ResourceEstimateReport {
  estimate: {
    model_weights_bytes: number;
    decoded_audio_bytes: number;
    stft_bytes: number;
    inference_bytes: number;
    output_bytes: number;
    temporary_bytes: number;
  };
  available_memory_bytes: number;
  memory_budget_bytes: number;
  running_jobs: number;
  reserved_memory_bytes: number;
  recommendation: string;
}

export type JobEvent =
  | { type: "started"; job_id: number }
  | { type: "progress"; job_id: number; stage: string; fraction: number }
  | { type: "stem_done"; job_id: number; stem: string; path: string }
  | { type: "provider_selected"; job_id: number; requested: string; active: string; fallback_used: boolean; detail: string }
  | { type: "completed"; job_id: number }
  | { type: "failed"; job_id: number; error: string };

export interface JobStatus {
  id: number;
  status: "queued" | "running" | "completed" | "failed" | "cancelled";
  stage: string;
  fraction: number;
}

export interface SubmitJobArgs {
  inputPath: string;
  outputDir: string;
  modelId: string;
  segmentSize?: number;
  overlap?: number;
  exportFormat?: string;
  mp3Bitrate?: number;
  useGpu?: boolean;
  cpuFallback?: boolean;
  exportStems?: "both" | "vocals" | "instrumental";
  sampleSeconds?: number | null;
  filenameTemplate?: string;
  separateJobFolder?: boolean;
  workflow?: ProcessingWorkflow | null;
}

export interface ProcessingWorkflow {
  name: string;
  stages: Array<{ id: string; model_id: string; input_stems: string[]; output_stems: string[] }>;
}

export const api = {
  detectProviders: () => invoke<ProviderInfo[]>("detect_providers"),
  listModels: () => invoke<ModelEntry[]>("list_models"),
  validateModel: (modelId: string) => invoke<ModelEntry>("validate_model", { modelId }),
  inspectModelCompatibility: (modelId: string) => invoke<ModelCompatibilityReport>("inspect_model_compatibility", { modelId }),
  listDownloadableModels: () => invoke<DownloadableModel[]>("list_downloadable_models"),
  downloadModel: (modelId: string) => invoke<ModelEntry>("download_model", { modelId }),
  listenModelDownloadProgress: (handler: (progress: ModelDownloadProgress) => void) =>
    listen<ModelDownloadProgress>("model://download-progress", handler),
  importModel: (path: string, displayName?: string) =>
    invoke<ModelEntry>("import_model", { path, displayName: displayName ?? null }),
  removeModel: (id: string) => invoke<boolean>("remove_model", { id }),
  hardwareInfo: () => invoke<HardwareInfo>("hardware_info"),
  audioPeaks: (path: string) => invoke<AudioWaveform>("audio_peaks", { path }),
  mixdownStems: (paths: string[], outputPath: string, gains: number[]) => invoke<string>("mixdown_stems", { paths, outputPath, gains }),
  mixdownStemsAligned: (paths: string[], outputPath: string, gains: number[], offsetsFrames: number[]) =>
    invoke<string>("mixdown_stems_aligned", { paths, outputPath, gains, offsetsFrames }),
  processAudioTool: (inputPath: string, outputPath: string, operation: "denoise" | "dereverb" | "time_stretch" | "pitch_shift" | "normalize", intensity: number) =>
    invoke<string>("process_audio_tool", { inputPath, outputPath, operation, intensity }),
  analyzeAudio: (path: string) => invoke<AudioMetrics>("analyze_audio", { path }),
  convertAudioBatch: (inputPaths: string[], outputDir: string, format: "wav" | "flac" | "mp3", mp3Bitrate = 320) =>
    invoke<BatchConversionResult>("convert_audio_batch", { inputPaths, outputDir, format, mp3Bitrate }),
  diagnosticReport: (args: {
    modelId: string | null;
    errorDetails: string | null;
    inputPath: string | null;
    outputDir: string | null;
  }) => invoke<DiagnosticReport>("diagnostic_report", args),
  estimateSegmentMemory: (modelId: string, segmentSize: number) =>
    invoke<number>("estimate_segment_memory", { modelId, segmentSize }),
  estimateJobMemory: (args: {
    modelId: string;
    segmentSize: number;
    overlap: number;
    inputPath: string | null;
    sampleSeconds: number | null;
    exportStems: "both" | "vocals" | "instrumental";
  }) =>
    invoke<ResourceEstimateReport>("estimate_job_memory", {
      modelId: args.modelId,
      segmentSize: args.segmentSize,
      overlap: args.overlap,
      inputPath: args.inputPath,
      sampleSeconds: args.sampleSeconds,
      exportStems: args.exportStems,
    }),
  submitJob: (args: SubmitJobArgs) =>
    invoke<number>("submit_job", {
      args: {
        input_path: args.inputPath,
        output_dir: args.outputDir,
        model_id: args.modelId,
        segment_size: args.segmentSize ?? null,
        overlap: args.overlap ?? null,
        export_format: args.exportFormat ?? null,
        mp3_bitrate: args.mp3Bitrate ?? null,
        use_gpu: args.useGpu ?? false,
        cpu_fallback: args.cpuFallback ?? true,
        export_stems: args.exportStems ?? "both",
        sample_seconds: args.sampleSeconds ?? null,
      },
    }),
  cancelJob: (jobId: number) => invoke<boolean>("cancel_job", { jobId }),
  listJobs: () => invoke<JobStatus[]>("list_jobs"),
  listenJobEvents: (handler: (ev: JobEvent) => void) => listen<JobEvent>("job://events", handler),
};

export async function audioFileUrl(path: string): Promise<string> {
  if (!isTauri()) {
    throw new Error("Local audio playback is available only in the desktop app.");
  }
  const { convertFileSrc } = await import("@tauri-apps/api/core");
  return convertFileSrc(path);
}

// File dialogs (via tauri-plugin-dialog) — only usable inside the desktop app.
export async function pickFile(title: string, extensions: string[]): Promise<string | null> {
  if (!isTauri()) return null;
  const { open } = await import("@tauri-apps/plugin-dialog");
  const result = await open({ multiple: false, title, filters: [{ name: "audio", extensions }] });
  return typeof result === "string" ? result : null;
}

export async function pickFiles(title: string, extensions: string[]): Promise<string[]> {
  if (!isTauri()) return [];
  const { open } = await import("@tauri-apps/plugin-dialog");
  const result = await open({ multiple: true, title, filters: [{ name: "audio", extensions }] });
  if (Array.isArray(result)) return result;
  return typeof result === "string" ? [result] : [];
}

export async function listenFileDrops(handler: (paths: string[]) => void): Promise<() => void> {
  if (!isTauri()) return () => undefined;
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  return getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type === "drop") handler(event.payload.paths);
  });
}

export async function pickDirectory(title: string): Promise<string | null> {
  if (!isTauri()) return null;
  const { open } = await import("@tauri-apps/plugin-dialog");
  const result = await open({ directory: true, title });
  return typeof result === "string" ? result : null;
}

export async function saveFile(title: string, extensions: string[]): Promise<string | null> {
  if (!isTauri()) return null;
  const { save } = await import("@tauri-apps/plugin-dialog");
  return save({ title, filters: [{ name: "audio", extensions }] });
}

export async function openExternalUrl(url: string): Promise<void> {
  if (isTauri()) {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
    return;
  }

  window.open(url, "_blank", "noopener,noreferrer");
}
