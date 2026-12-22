import { locale, tr } from "../lib/i18n";
import { useEffect, useRef, useState } from "react";
import { Icon } from "../components/Icon";
import { useApp } from "../state/store";

export function LogPanel({ profileId }: { profileId: string }) {
  const all = useApp((s) => s.logs);
  // Com várias VPNs ligadas, cada perfil mostra só as linhas dele e as gerais.
  const logs = all.filter((l) => !l.profile_id || l.profile_id === profileId);
  const clear = useApp((s) => s.clearLogs);
  const notify = useApp((s) => s.notify);
  const [open, setOpen] = useState(false);
  const [onlyProblems, setOnlyProblems] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const problems = logs.filter((l) => l.level !== "info").length;
  const shown = onlyProblems ? logs.filter((l) => l.level !== "info") : logs;

  useEffect(() => {
    const el = box.current;
    if (el && el.scrollHeight - el.scrollTop - el.clientHeight < 60) el.scrollTop = el.scrollHeight;
  }, [shown.length, open]);

  const copy = async () => {
    const text = logs.map((l) => `${new Date(l.at).toLocaleTimeString(locale)}  ${l.line}`).join("\n");
    try {
      await navigator.clipboard.writeText(text);
      notify(tr("Registro copiado. A senha e o cookie nunca aparecem nele.", "Log copied. The password and cookie never appear in it."));
    } catch {
      notify(tr("Não consegui copiar o registro.", "Couldn't copy the log."), "error");
    }
  };

  return (
    <section className={`log ${open ? "open" : ""}`}>
      <header className="log-head">
        <button className="log-toggle" onClick={() => setOpen(!open)} aria-expanded={open}>
          <span className={`chev ${open ? "open" : ""}`}>
            <Icon name="chevron" size={13} />
          </span>
          <Icon name="terminal" size={14} />{tr(" Registro", " Log")}
          <span className="count">{logs.length}</span>
          {problems > 0 && <span className="count warn">{problems} {problems === 1 ? tr("aviso", "warning") : tr("avisos", "warnings")}</span>}
        </button>
        {open && (
          <span className="log-actions">
            <label className="check small">
              <input type="checkbox" checked={onlyProblems} onChange={(e) => setOnlyProblems(e.target.checked)} />
              {tr("Só avisos e erros", "Warnings and errors only")}
            </label>
            <button className="icon-btn" onClick={copy} title={tr("Copiar", "Copy")} aria-label={tr("Copiar registro", "Copy log")}>
              <Icon name="copy" size={14} />
            </button>
            <button className="icon-btn" onClick={clear} title={tr("Limpar", "Clear")} aria-label={tr("Limpar registro", "Clear log")}>
              <Icon name="trash" size={14} />
            </button>
          </span>
        )}
      </header>
      {open && (
        <div className="log-body" ref={box}>
          {shown.map((l) => (
            <div key={l.id} className={`log-line ${l.level}`}>
              <span className="ts">{new Date(l.at).toLocaleTimeString(locale)}</span>
              {l.line}
            </div>
          ))}
          {shown.length === 0 && <div className="log-empty">{tr("Nada por aqui ainda.", "Nothing here yet.")}</div>}
        </div>
      )}
    </section>
  );
}
