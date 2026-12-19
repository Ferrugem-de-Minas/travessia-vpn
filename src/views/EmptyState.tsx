import { Icon } from "../components/Icon";
import { Logo } from "../components/Logo";
import { useApp } from "../state/store";

export function EmptyState() {
  const edit = useApp((s) => s.edit);
  return (
    <div className="empty">
      <Logo size={64} />
      <h1>Bem-vindo ao Travessia</h1>
      <p>Crie um perfil com o endereço do gateway da VPN da empresa. Funciona com login único (SSO), usuário e senha ou certificado.</p>
      <button className="primary large" onClick={() => edit("new")}>
        <Icon name="plus" /> Criar o primeiro perfil
      </button>
      <ul className="features">
        <li>
          <Icon name="shieldCheck" size={15} /> Senhas no cofre do sistema
        </li>
        <li>
          <Icon name="infinity" size={15} /> Reconexão automática
        </li>
        <li>
          <Icon name="key" size={15} /> Código de 2 fatores
        </li>
      </ul>
    </div>
  );
}
