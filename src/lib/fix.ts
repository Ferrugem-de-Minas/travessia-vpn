import type { DiagnoseFix, Profile } from "../api/types";

/** Aplica no perfil o conserto que o diagnóstico sugeriu. */
export function applyFix(p: Profile, fix: DiagnoseFix): Profile {
  switch (fix.kind) {
    case "use_vpn_dns":
      return { ...p, set_dns: true };
    case "use_vpn_routes":
      return { ...p, set_routes: true };
    case "add_domain":
      return { ...p, dns_domains: [...new Set([...p.dns_domains, fix.domain])] };
  }
}
