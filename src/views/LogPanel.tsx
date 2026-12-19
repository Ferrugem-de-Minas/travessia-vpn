import { useEffect, useRef, useState } from "react";
import { Icon } from "../components/Icon";
import { useApp } from "../state/store";

export function LogPanel() {
  const logs = useApp((s) => s.logs);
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
    const text = logs.map((l) => `${new Date(l.at).toLocaleTimeString("pt-BR")}  ${l.line}`).join("\n");
    try {
      await navigator.clipboard.writeText(text);
      notify("Registro copiado. A senha e o cookie nunca aparecem nele.");
    } catch {
      notify("Não consegui copiar o registro.", "error");
    }
  };

  return (
    <section className={`log ${open ? "open" : ""}`}>
      <header className="log-head">
        <button className="log-toggle" onClick={() => setOpen(!open)} aria-expanded={open}>
          <span className={`chev ${open ? "open" : ""}`}>
            <Icon name="chevron" size={13} />
          </span>
          <Icon name="terminal" size={14} /> Registro
          <span className="count">{logs.length}</span>
          {problems > 0 && <span className="count warn">{problems} {problems === 1 ? "aviso" : "avisos"}</span>}
        </button>
        {open && (
          <span className="log-actions">
            <label className="check small">
              <input type="checkbox" checked={onlyProblems} onChange={(e) => setOnlyProblems(e.target.checked)} />
              Só avisos e erros
            </label>
            <button className="icon-btn" onClick={copy} title="Copiar" aria-label="Copiar registro">
              <Icon name="copy" size={14} />
            </button>
            <button className="icon-btn" onClick={clear} title="Limpar" aria-label="Limpar registro">
              <Icon name="trash" size={14} />
            </button>
          </span>
        )}
      </header>
      {open && (
        <div className="log-body" ref={box}>
          {shown.map((l) => (
            <div key={l.id} className={`log-line ${l.level}`}>
              <span className="ts">{new Date(l.at).toLocaleTimeString("pt-BR")}</span>
              {l.line}
            </div>
          ))}
          {shown.length === 0 && <div className="log-empty">Nada por aqui ainda.</div>}
        </div>
      )}
    </section>
  );
}
