import { tr } from "../lib/i18n";
import { create } from "zustand";
import { api, errorText } from "../api/commands";
import type { AppSettings, Environment, LogLine, Profile, Status } from "../api/types";

export interface LogEntry extends LogLine {
  id: number;
  at: number;
}

interface AppStore {
  profiles: Profile[];
  selectedId: string | null;
  status: Status;
  logs: LogEntry[];
  env: Environment | null;
  settings: AppSettings | null;
  /** Perfil aberto no editor: um existente, "new" ou nenhum. */
  editing: Profile | "new" | null;
  settingsOpen: boolean;
  toast: { text: string; tone: "info" | "error" } | null;

  loadProfiles: () => Promise<void>;
  select: (id: string) => void;
  setStatus: (s: Status) => void;
  log: (line: string, level?: LogLine["level"]) => void;
  clearLogs: () => void;
  edit: (p: Profile | "new" | null) => void;
  openSettings: (open: boolean) => void;
  notify: (text: string, tone?: "info" | "error") => void;
  refreshSettings: () => Promise<void>;
}

let logId = 0;
let toastTimer: ReturnType<typeof setTimeout> | undefined;
const MAX_LOGS = 2000;

export const useApp = create<AppStore>((set, get) => ({
  profiles: [],
  selectedId: null,
  status: { state: "idle", message: tr("Desconectado", "Disconnected"), profile_id: null, ip: null, iface: null, dns: [], untrusted_digest: null, since: null },
  logs: [],
  env: null,
  settings: null,
  editing: null,
  settingsOpen: false,
  toast: null,

  loadProfiles: async () => {
    const profiles = await api.listProfiles();
    const { selectedId, status } = get();
    const keep = profiles.find((p) => p.id === selectedId)?.id;
    set({ profiles, selectedId: keep ?? status.profile_id ?? profiles[0]?.id ?? null });
  },
  select: (id) => set({ selectedId: id }),
  setStatus: (status) => set({ status }),
  log: (line, level = "info") => {
    const logs = [...get().logs, { id: ++logId, at: Date.now(), line, level }];
    set({ logs: logs.length > MAX_LOGS ? logs.slice(-MAX_LOGS) : logs });
  },
  clearLogs: () => set({ logs: [] }),
  edit: (editing) => set({ editing }),
  openSettings: (settingsOpen) => set({ settingsOpen }),
  notify: (text, tone = "info") => {
    clearTimeout(toastTimer);
    set({ toast: { text, tone } });
    toastTimer = setTimeout(() => set({ toast: null }), 4500);
  },
  refreshSettings: async () => {
    try {
      set({ settings: await api.settings() });
    } catch (e) {
      get().notify(errorText(e), "error");
    }
  },
}));

export const useSelected = () => useApp((s) => s.profiles.find((p) => p.id === s.selectedId) ?? null);
