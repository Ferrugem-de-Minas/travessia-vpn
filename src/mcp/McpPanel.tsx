import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { locale, tr } from "../lib/i18n";
import { grants, revoke } from "./grants";
import { history, message, undoable, undoFromScreen, type Entry } from "./bridge";

/** Botão "Claude": como ligar o Claude Code ao app e o que ele já fez nesta sessão. */
export function McpButton({ className }: { className?: string }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" className={className} onClick={() => setOpen(true)} title={tr("Usar pelo terminal com o Claude", "Use from the terminal with Claude")}>
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <path d="M4 5h16v14H4zM8 10l3 2-3 2M13 15h3" />
        </svg>{" "}
        Claude
      </button>
      {open && createPortal(<Panel close={() => setOpen(false)} />, document.body)}
    </>
  );
}

function Panel({ close }: { close: () => void }) {
  const entries = useSyncExternalStore(history.subscribe, history.get);
  const allowed = useSyncExternalStore(grants.subscribe, grants.get);
  const [command, setCommand] = useState("");
  const [copied, setCopied] = useState(false);
  const closeButton = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    invoke<string>("mcp_command").then(setCommand);
    closeButton.current?.focus();
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [close]);

  return (
    <div className="mcp-backdrop" onMouseDown={(e) => e.target === e.currentTarget && close()}>
      <div className="mcp-ask" role="dialog" aria-modal="true" aria-label={tr("Claude pelo terminal", "Claude from the terminal")}>
        <p className="mcp-title">{tr("Claude pelo terminal", "Claude from the terminal")}</p>
        <p>{tr("Com o Travessia aberto, peça o que quiser pelo Claude Code do terminal. Para ligar os dois, rode uma vez:", "With Travessia open, ask for anything through Claude Code in the terminal. To connect the two, run once:")}</p>
        <div className="mcp-command">
          <code>{command}</code>
          <button
            type="button"
            onClick={async () => {
              await navigator.clipboard.writeText(command);
              setCopied(true);
            }}
          >
            {copied ? tr("Copiado", "Copied") : tr("Copiar", "Copy")}
          </button>
        </div>
        {allowed.length > 0 && <p className="mcp-title mcp-line">{tr("Ligam sem confirmar", "Allowed without confirming")}</p>}
        {allowed.map((g) => (
          <div key={g.hash} className="mcp-entry">
            <p>{g.program}</p>
            <p className="mcp-from">{g.target}</p>
            <button type="button" onClick={() => revoke(g.program, g.target)}>
              {tr("Retirar", "Remove")}
            </button>
          </div>
        ))}
        <p className="mcp-title mcp-line">{tr("Feito pelo terminal", "Done from the terminal")}</p>
        {entries.length ? (
          [...entries].reverse().map((entry) => <Request key={entry.at} entry={entry} />)
        ) : (
          <p className="mcp-from">{tr("Nada ainda nesta sessão.", "Nothing in this session yet.")}</p>
        )}
        <div className="mcp-buttons">
          <button ref={closeButton} type="button" onClick={close}>
            {tr("Fechar", "Close")}
          </button>
        </div>
      </div>
    </div>
  );
}

function Request({ entry }: { entry: Entry }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const undo = async () => {
    setBusy(true);
    setError("");
    await undoFromScreen(entry).catch((e) => setError(tr(`Não consegui desfazer tudo: ${message(e)}`, `Couldn't undo everything: ${message(e)}`)));
    setBusy(false);
  };
  const kept = entry.kept;
  return (
    <div className="mcp-entry">
      <p className="mcp-from">{new Date(entry.at).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })}</p>
      <ul>
        {entry.steps.map((s, i) => (
          <li key={i}>{s.label}</li>
        ))}
      </ul>
      {entry.undone ? (
        <p className="mcp-from">
          {tr("Desfeito.", "Undone.")}
          {kept > 0 &&
            tr(
              ` ${kept} ${kept === 1 ? "item ficou como está, porque mudou" : "itens ficaram como estão, porque mudaram"} depois.`,
              ` ${kept} ${kept === 1 ? "item was left as it is because it changed" : "items were left as they are because they changed"} afterwards.`,
            )}
        </p>
      ) : (
        entry.steps.some((s) => s.undo) && (
          <button type="button" disabled={busy || undoable() !== entry} onClick={undo}>
            {tr("Desfazer", "Undo")}
          </button>
        )
      )}
      {error && <p className="mcp-error">{error}</p>}
    </div>
  );
}
