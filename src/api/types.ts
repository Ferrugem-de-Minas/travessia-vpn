// Espelho dos tipos que o backend em Rust serializa.

export type AuthKind = "saml" | "password" | "certificate";
export type LoginMode = "system" | "embedded";

export interface Profile {
  id: string;
  name: string;
  host: string;
  port: number;
  realm: string;
  auth: AuthKind;
  username: string;
  ask_otp: boolean;
  cert_path: string;
  key_path: string;
  login_mode: LoginMode;
  saml_port: number;
  trusted_certs: string[];
  set_dns: boolean;
  set_routes: boolean;
  half_internet_routes: boolean;
  always_up: boolean;
  /** A VPN vale só para os programas abertos no espaço dela. */
  isolated: boolean;
  direct_internet: boolean;
  split_dns: boolean;
  dns_domains: string[];
  /** 0 = não avisar antes de a sessão acabar. */
  session_hours: number;
}

export type VpnState =
  | "idle"
  | "waiting_login"
  | "exchanging"
  | "authorizing"
  | "connecting"
  | "connected"
  | "reconnecting"
  | "disconnecting"
  | "error";

export interface Status {
  state: VpnState;
  message: string;
  profile_id: string | null;
  ip: string | null;
  iface: string | null;
  dns: string[];
  untrusted_digest: string | null;
  since: number | null;
  expires_at: number | null;
  isolated: boolean;
}

export interface DesktopApp {
  id: string;
  name: string;
}

export type SpaceTarget = { kind: "terminal" } | { kind: "browser"; url?: string } | { kind: "app"; id: string };

export type DiagnoseFix = { kind: "use_vpn_dns" } | { kind: "use_vpn_routes" } | { kind: "add_domain"; domain: string };

export interface DiagnoseStep {
  level: "ok" | "warn" | "fail";
  text: string;
  fix: DiagnoseFix | null;
}

export interface LogLine {
  line: string;
  level: "info" | "warn" | "error";
  profile_id?: string;
}

export interface Traffic {
  rx_bytes: number;
  tx_bytes: number;
}

export interface Environment {
  helper_path: string;
  helper_installed: boolean;
  helper_protocol: number | null;
  helper_outdated: boolean;
  openfortivpn_version: string | null;
  pkexec_installed: boolean;
  slirp4netns_installed: boolean;
}

export interface Settings {
  close_to_tray: boolean;
  start_minimized: boolean;
  notifications: boolean;
  auto_connect_id: string | null;
}

export interface AppSettings extends Settings {
  launch_at_login: boolean;
}

export interface Credentials {
  password?: string;
  otp?: string;
  passphrase?: string;
  remember?: boolean;
}

export const FREE_STATES: VpnState[] = ["idle", "error"];

export function emptyProfile(): Profile {
  return {
    id: "",
    name: "",
    host: "",
    port: 443,
    realm: "",
    auth: "saml",
    username: "",
    ask_otp: false,
    cert_path: "",
    key_path: "",
    login_mode: "system",
    saml_port: 8020,
    trusted_certs: [],
    set_dns: true,
    set_routes: true,
    half_internet_routes: false,
    always_up: false,
    isolated: false,
    direct_internet: true,
    split_dns: false,
    dns_domains: [],
    session_hours: 0,
  };
}
