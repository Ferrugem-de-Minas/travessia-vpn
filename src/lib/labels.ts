import type { IconName } from "../components/Icon";
import type { AuthKind, VpnState } from "../api/types";

export const stateLabel: Record<VpnState, string> = {
  idle: "Desconectado",
  waiting_login: "Aguardando o login",
  exchanging: "Validando o login",
  authorizing: "Aguardando permissão",
  connecting: "Conectando",
  connected: "Conectado",
  reconnecting: "Reconectando",
  disconnecting: "Desconectando",
  error: "Não conectado",
};

export const authLabel: Record<AuthKind, string> = {
  saml: "Login da empresa (SSO)",
  password: "Usuário e senha",
  certificate: "Certificado",
};

export const authShort: Record<AuthKind, string> = {
  saml: "SSO",
  password: "Senha",
  certificate: "Certificado",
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
