import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type UpdateChannel = "stable" | "nightly";

export interface RuntimeAsset {
  name: string;
  download_url: string;
  size: number;
  sha256: string | null;
}

export interface BackendOption {
  backend_id: string;
  display_name: string;
  compatible: boolean;
  recommended: boolean;
  compatibility_reason: string | null;
  main_asset: RuntimeAsset;
  vendor_id: string | null;
  vendor_asset: RuntimeAsset | null;
  total_download_size: number;
  vendor_cached: boolean;
}

export interface CatalogRelease {
  release_id: string;
  channel: UpdateChannel;
  version_tag: string;
  build_tag: string;
  build_number: number;
  title: string;
  notes: string | null;
  published_at: string;
  html_url: string;
  backends: BackendOption[];
}

export interface InstalledRuntime {
  runtime_id: string;
  family: string;
  backend_id: string;
  display_name: string;
  channel: UpdateChannel;
  version_tag: string;
  build_tag: string;
  build_number: number;
  install_dir: string;
  executable_rel_path: string;
  vendor_id: string | null;
  size_bytes: number;
  installed_at: number;
  sha256: string | null;
  verified: boolean;
  is_active: boolean;
  is_previous: boolean;
}

export interface RuntimeState {
  active_runtime_id: string | null;
  previous_runtime_id: string | null;
  channel: UpdateChannel;
  auto_update: boolean;
  max_versions_per_backend: number;
  last_checked_at: number | null;
}

export interface HardwareCapabilities {
  os: string;
  arch: string;
  gpu_name: string;
  gpu_vendor: string;
  vram_mb: number;
  compute_cap: number | null;
  cuda_driver_version: number | null;
  nvidia_driver_str: string | null;
  has_avx2: boolean;
  recommended_backend: string;
}

export interface UpdateAvailableInfo {
  current_runtime_id: string | null;
  current_build: number | null;
  target_release_id: string;
  target_version_tag: string;
  target_build: number;
  target_backend_id: string;
  download_size: number;
}

export interface RuntimeOverview {
  state: RuntimeState;
  hardware: HardwareCapabilities;
  installed: InstalledRuntime[];
  catalog: CatalogRelease[];
  update_available: UpdateAvailableInfo | null;
  runtimes_dir: string;
  offline_fallback: boolean;
}

export interface RuntimeProgressEvent {
  runtime_id: string;
  stage:
    | "downloading_vendor"
    | "downloading_backend"
    | "verifying"
    | "extracting"
    | "testing"
    | "done"
    | "error";
  file_name: string;
  downloaded: number;
  total: number;
  percent: number;
  error: string | null;
}

export const runtimeApi = {
  getOverview(forceRefresh = false): Promise<RuntimeOverview> {
    return invoke("get_runtime_overview", { forceRefresh });
  },

  installRuntime(params: {
    releaseId: string;
    backendId?: string;
    activate?: boolean;
  }): Promise<InstalledRuntime> {
    return invoke("install_runtime", {
      releaseId: params.releaseId,
      backendId: params.backendId ?? null,
      activate: params.activate ?? true,
    });
  },

  selectRuntime(runtimeId: string): Promise<InstalledRuntime> {
    return invoke("select_runtime", { runtimeId });
  },

  rollbackRuntime(): Promise<InstalledRuntime> {
    return invoke("rollback_runtime");
  },

  removeRuntime(runtimeId: string): Promise<void> {
    return invoke("remove_runtime", { runtimeId });
  },

  updateSettings(params: {
    channel?: UpdateChannel;
    autoUpdate?: boolean;
    maxVersionsPerBackend?: number;
  }): Promise<RuntimeState> {
    return invoke("update_runtime_settings", {
      channel: params.channel ?? null,
      autoUpdate: params.autoUpdate ?? null,
      maxVersionsPerBackend: params.maxVersionsPerBackend ?? null,
    });
  },

  openFolder(runtimeId?: string): Promise<void> {
    return invoke("open_runtime_folder", { runtimeId: runtimeId ?? null });
  },

  maybeAutoUpdate(): Promise<InstalledRuntime | null> {
    return invoke("maybe_auto_update_runtime");
  },

  onProgress(cb: (ev: RuntimeProgressEvent) => void): Promise<UnlistenFn> {
    return listen<RuntimeProgressEvent>("runtime-install-progress", (e) => cb(e.payload));
  },
};

export function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let val = bytes;
  let i = 0;
  while (val >= 1024 && i < units.length - 1) {
    val /= 1024;
    i++;
  }
  return `${val.toFixed(i === 0 ? 0 : 2)} ${units[i]}`;
}
