/**
 * Programas que a pessoa autorizou a ligar uma coisa específica sem confirmar cada vez.
 * Quem autoriza é ela, na janela. Aqui fica só o resumo do código, nunca o código.
 */
import { Cell } from "./bridge";

export interface Grant {
  hash: string;
  program: string;
  /** Nome do que foi autorizado, só para mostrar. */
  target: string;
  /** Resumo da configuração que a pessoa viu: se mudar depois, volta a perguntar. */
  config: string;
  /** Horário dos usos da última hora. */
  used: number[];
}

const KEY = "mcp.grants";
const HOUR = 3_600_000;
export const MAX_PER_HOUR = 12;

function read(): Grant[] {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "[]");
  } catch {
    return [];
  }
}

export const grants = new Cell<Grant[]>(read());

function save(list: Grant[]) {
  grants.set(list);
  try {
    localStorage.setItem(KEY, JSON.stringify(list));
  } catch {
    // Sem armazenamento, vale só enquanto o app estiver aberto.
  }
}

const hex = (bytes: Uint8Array) => [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
const digest = async (text: string) => hex(new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text))));

/** Autorizar de novo o mesmo programa para a mesma coisa troca a autorização antiga. */
export async function authorize(program: string, target: string, config: unknown): Promise<string> {
  const code = hex(crypto.getRandomValues(new Uint8Array(32)));
  const grant = { hash: await digest(code), program, target, config: await digest(JSON.stringify(config)), used: [] };
  save([...grants.get().filter((g) => g.program !== program || g.target !== target), grant]);
  return code;
}

export function revoke(program?: string, target?: string): number {
  const before = grants.get();
  const kept = before.filter((g) => (program && g.program !== program) || (target && g.target !== target));
  save(kept);
  return before.length - kept.length;
}

/** O programa que pode ligar isto agora, já contando este uso; `null` quando é preciso confirmar. */
export async function use(code: string | undefined, config: unknown, now = Date.now()): Promise<string | null> {
  if (!code) return null;
  const [hash, wanted] = await Promise.all([digest(code), digest(JSON.stringify(config))]);
  const grant = grants.get().find((g) => g.hash === hash);
  if (!grant || grant.config !== wanted) return null;
  const recent = grant.used.filter((t) => now - t < HOUR);
  if (recent.length >= MAX_PER_HOUR) return null;
  save(grants.get().map((g) => (g.hash === hash ? { ...g, used: [...recent, now] } : g)));
  return grant.program;
}
