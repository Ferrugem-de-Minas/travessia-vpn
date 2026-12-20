import { tr } from "./i18n";
import type { IconName } from "../components/Icon";
import type { AuthKind, VpnState } from "../api/types";

export const stateLabel: Record<VpnState, string> = {
  idle: tr("Desconectado", "Disconnected"),
  waiting_login: tr("Aguardando o login", "Waiting for login"),
  exchanging: tr("Validando o login", "Validating login"),
  authorizing: tr("Aguardando permissão", "Waiting for permission"),
  connecting: tr("Conectando", "Connecting"),
  connected: tr("Conectado", "Connected"),
  reconnecting: tr("Reconectando", "Reconnecting"),
  disconnecting: tr("Desconectando", "Disconnecting"),
  error: tr("Não conectado", "Not connected"),
};

export const authLabel: Record<AuthKind, string> = {
  saml: tr("Login da empresa (SSO)", "Company login (SSO)"),
  password: tr("Usuário e senha", "Username and password"),
  certificate: tr("Certificado", "Certificate"),
};

export const authShort: Record<AuthKind, string> = {
  saml: "SSO",
  password: tr("Senha", "Password"),
  certificate: tr("Certificado", "Certificate"),
};

export const authIcon: Record<AuthKind, IconName> = {
  saml: "globe",
  password: "user",
  certificate: "badge",
};

/** Em andamento: o botão vira "Cancelar". */
export const BUSY: VpnState[] = ["waiting_login", "exchanging", "authorizing", "connecting", "disconnecting"];

export function tone(state: VpnState): "on" | "busy" | "err" | "off" {
  if (state === "connected") return "on";
  if (state === "error") return "err";
  if (BUSY.includes(state) || state === "reconnecting") return "busy";
  return "off";
}
