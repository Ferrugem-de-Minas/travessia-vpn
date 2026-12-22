import { useState } from "react";
import { api, errorText } from "../api/commands";
import type { DiagnoseFix, DiagnoseStep, Profile } from "../api/types";
import { Icon } from "../components/Icon";
import { tr } from "../lib/i18n";
import { applyFix } from "../lib/fix";
import { useApp } from "../state/store";

const fixLabel = (fix: DiagnoseFix): string => {
  switch (fix.kind) {
    case "use_vpn_dns":
      return tr("Usar o DNS da VPN", "Use the VPN's DNS");
    case "use_vpn_routes":
      return tr("Usar as rotas da VPN", "Use the VPN routes");
    case "add_domain":
      return tr(`Mandar ${fix.domain} para a VPN`, `Send ${fix.domain} to the VPN`);
  }
};

/** "Não abre?": acha o motivo e, quando dá, conserta o perfil. */
export function DiagnosePanel({ profile }: { profile: Profile }) {
  const { notify, loadProfiles } = useApp.getState();
  const [target, setTarget] = useState("");
  const [steps, setSteps] = useState<DiagnoseStep[] | null>(null);
  const [busy, setBusy] = useState(false);

  const run = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setSteps(null);
    try {
      setSteps(await api.diagnose(profile.id, target));
    } catch (err) {
      notify(errorText(err), "error");
    } finally {
      setBusy(false);
    }
  };

  const fix = async (f: DiagnoseFix) => {
    try {
      await api.saveProfile(applyFix(profile, f));
      await loadProfiles();
      setSteps(null);
      notify(tr("Perfil corrigido. Desconecte e conecte de novo para valer.", "Profile fixed. Disconnect and connect again to apply it."));
    } catch (err) {
      notify(errorText(err), "error");
    }
  };

  return (
    <section className="space">
      <div className="space-head">
        <strong>{tr("Algo não abre?", "Something won't open?")}</strong>
        <span>{tr("Diga o endereço e o Travessia mostra onde está o problema.", "Enter the address and Travessia shows where the problem is.")}</span>
      </div>
      <form className="space-actions" onSubmit={run}>
        <input value={target} onChange={(e) => setTarget(e.target.value)} placeholder={tr("jira.empresa.com ou 10.0.0.5:22", "jira.company.com or 10.0.0.5:22")} aria-label={tr("Endereço que não abre", "Address that won't open")} spellCheck={false} />
        <button type="submit" disabled={busy}>
          <Icon name="refresh" size={15} /> {busy ? tr("Verificando…", "Checking…") : tr("Descobrir o motivo", "Find out why")}
        </button>
      </form>
      {steps && (
        <ul className="steps" role="status">
          {steps.map((s, i) => (
            <li key={i} className={s.level}>
              <Icon name={s.level === "ok" ? "check" : "alert"} size={15} />
              <span>{s.text}</span>
              {s.fix && (
                <button type="button" onClick={() => fix(s.fix!)}>
                  {fixLabel(s.fix)}
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
