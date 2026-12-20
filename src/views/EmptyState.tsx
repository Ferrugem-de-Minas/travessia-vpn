import { tr } from "../lib/i18n";
import { Icon } from "../components/Icon";
import { Logo } from "../components/Logo";
import { useApp } from "../state/store";

export function EmptyState() {
  const edit = useApp((s) => s.edit);
  return (
    <div className="empty">
      <Logo size={64} />
      <h1>{tr("Bem-vindo ao Travessia", "Welcome to Travessia")}</h1>
      <p>{tr("Crie um perfil com o endereço do gateway da VPN da empresa. Funciona com login único (SSO), usuário e senha ou certificado.", "Create a profile with your company's VPN gateway address. Works with single sign-on (SSO), username and password, or a certificate.")}</p>
      <button className="primary large" onClick={() => edit("new")}>
        <Icon name="plus" />{tr(" Criar o primeiro perfil", " Create the first profile")}
      </button>
      <ul className="features">
        <li>
          <Icon name="shieldCheck" size={15} />{tr(" Senhas no cofre do sistema", " Passwords in the system vault")}
        </li>
        <li>
          <Icon name="infinity" size={15} />{tr(" Reconexão automática", " Automatic reconnection")}
        </li>
        <li>
          <Icon name="key" size={15} />{tr(" Código de 2 fatores", " Two-factor code")}
        </li>
      </ul>
    </div>
  );
}
