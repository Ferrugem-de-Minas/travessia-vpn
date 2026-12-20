import { tr } from "./i18n";

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  const text = v.toFixed(v < 10 ? 1 : 0);
  return `${tr(text.replace(".", ","), text)} ${units[i]}`;
}

export function formatRate(bytesPerSecond: number): string {
  return `${formatBytes(Math.max(0, Math.round(bytesPerSecond)))}/s`;
}

/** 3725 -> "1h 02min"; 65 -> "1min 05s". */
export function formatDuration(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  if (h) return `${h}h ${String(m).padStart(2, "0")}min`;
  if (m) return `${m}min ${String(r).padStart(2, "0")}s`;
  return `${r}s`;
}

/**
 * Aceita colar "https://vpn.x.com:10443/remote/login" e separa host e porta.
 * Devolve a porta só se ela veio no texto.
 */
export function splitGateway(text: string): { host: string; port: number | null } {
  let host = text.trim().replace(/^[a-z]+:\/\//i, "").split("/")[0];
  let port: number | null = null;
  const m = host.match(/^(.*):(\d+)$/);
  if (m) {
    host = m[1];
    port = Number(m[2]);
  }
  return { host: host.toLowerCase(), port };
}
