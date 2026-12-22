import { invoke } from "@tauri-apps/api/core";
import type { AppSettings, Credentials, DesktopApp, DiagnoseStep, Environment, Profile, Settings, SpaceTarget, Status, Traffic } from "./types";

/** Erros do backend chegam como texto; aqui viram sempre uma mensagem. */
export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

export const api = {
  listProfiles: () => invoke<Profile[]>("list_profiles"),
  saveProfile: (profile: Profile) => invoke<Profile>("save_profile", { profile }),
  deleteProfile: (id: string) => invoke<void>("delete_profile", { id }),
  trustCertificate: (id: string, digest: string) => invoke<Profile>("trust_certificate", { id, digest }),
  connect: (id: string, credentials?: Credentials) => invoke<void>("connect", { id, credentials }),
  disconnect: (id: string) => invoke<void>("disconnect", { id }),
  statuses: () => invoke<Status[]>("get_statuses"),
  traffic: (id: string) => invoke<Traffic | null>("get_traffic", { id }),
  openInVpn: (id: string, target: SpaceTarget) => invoke<void>("open_in_vpn", { id, target }),
  listApps: () => invoke<DesktopApp[]>("list_apps"),
  spacePrograms: (id: string) => invoke<string[]>("space_programs", { id }),
  diagnose: (id: string, target: string) => invoke<DiagnoseStep[]>("diagnose", { id, target }),
  savedSecrets: (id: string) => invoke<{ password: boolean; passphrase: boolean }>("saved_secrets", { id }),
  forgetSecrets: (id: string) => invoke<void>("forget_secrets", { id }),
  environment: () => invoke<Environment>("check_environment"),
  settings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: Settings, launchAtLogin: boolean) =>
    invoke<void>("save_settings", { settings, launchAtLogin }),
  exportProfiles: (path: string) => invoke<number>("export_profiles", { path }),
  importProfiles: (path: string) => invoke<number>("import_profiles", { path }),
  version: () => invoke<string>("app_version"),
};
