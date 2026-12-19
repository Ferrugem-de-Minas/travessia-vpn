# Travessia

Cliente desktop (Tauri v2) para **SSL VPN de FortiGate com login SAML/SSO**, feito para Ubuntu.
É um app próprio, com nome e visual próprios. Ele fala o mesmo protocolo que o gateway espera e usa o
[openfortivpn](https://github.com/adrienverge/openfortivpn) para abrir o túnel.

## Como funciona

1. Você clica em **Conectar**.
2. O app abre o navegador em `https://<gateway>:<porta>/remote/saml/start?redirect=1` e fica escutando em
   `http://127.0.0.1:8020`.
3. Você faz o login da empresa (SSO, MFA etc.), sem limite de tempo.
4. No fim, o FortiGate manda o navegador de volta para `127.0.0.1:8020/?id=...`. O app pega esse id e troca
   pelo cookie de sessão (`SVPNCOOKIE`) direto no gateway.
5. O app pede sua senha do Ubuntu (janela do polkit) e roda o `travessia-helper` como root. O helper recebe o
   cookie pela entrada padrão (ele nunca aparece no `ps`) e inicia o `openfortivpn --cookie-on-stdin`.
6. Para desconectar, o app manda "stop" ao helper. Se o app fechar ou travar, o helper percebe e derruba o túnel.

Por que não usar o `--saml-login` do próprio openfortivpn? O Ubuntu 24.04 traz o openfortivpn 1.21, e o
login SAML só entrou na 1.23. Além disso, o `--saml-login` desiste depois de uns 50 segundos, o que é pouco
quando tem MFA. Do jeito que o Travessia faz, funciona com o pacote do Ubuntu.

## Instalar no Ubuntu (pacote pronto)

Testado para Ubuntu 24.04. No 22.04 o openfortivpn do repositório é antigo (1.17) mas também tem
`--cookie-on-stdin`, então deve funcionar.

```bash
sudo apt install ./Travessia_0.1.1_amd64.deb
```

O pacote instala junto `openfortivpn` e `pkexec`, e coloca:

- o app em `/usr/bin/travessia-vpn` (aparece no menu como **Travessia**);
- o helper em `/usr/lib/travessia-vpn/travessia-helper`;
- a regra do polkit em `/usr/share/polkit-1/actions/app.travessia.vpn.policy`.

Para remover: `sudo apt remove travessia`.

Também tem o `Travessia_0.1.1_amd64.AppImage`. Ele não instala o helper, então rode antes
`sudo ./scripts/instalar-helper.sh` (a partir da pasta do projeto) e `sudo apt install openfortivpn pkexec`.

## Usar

1. **+ Novo perfil**: dê um nome, coloque o gateway (o mesmo endereço que você usa hoje, por exemplo
   `vpn.empresa.com.br`) e a porta (muitas empresas usam 443 ou 10443). Pode colar o endereço inteiro com
   `https://` e porta que o app separa.
2. Realm só se a empresa usa (no outro cliente aparece como parte do endereço ou num campo próprio).
3. Clique em **Conectar**, faça o login no navegador e confirme sua senha do Ubuntu quando pedir.

### Se algo não der certo

- **O login termina no navegador e nada acontece:** o FortiGate pode não estar configurado para devolver o
  login a um navegador externo, ou usa outra porta. Em **Editar > Avançado**, confira a porta de retorno
  (padrão 8020, configurada no FortiGate como `saml-redirect-port`). Se não resolver, troque o perfil para
  **Janela do app**: o login acontece numa janela do Travessia e ele lê o cookie no final.
- **"A porta 8020 já está em uso":** feche outro cliente VPN que esteja aberto.
- **"Certificado não reconhecido":** acontece quando o gateway usa um certificado próprio da empresa. Confira a
  impressão digital com a TI e clique em **Confiar e conectar**. (No modo **Janela do app** isso não é
  possível; use o navegador do sistema nesse caso.)
- **Conecta mas nomes internos não resolvem:** com o systemd-resolved (padrão do Ubuntu), o helper entrega
  os DNS da VPN ao `resolvectl` na interface `ppp0`, mandando todas as consultas por eles enquanto a VPN
  estiver ativa. Confira com `resolvectl status ppp0`. Dá para desligar em **Avançado > Usar o DNS da VPN**.
- O **Registro** mostra a saída do openfortivpn (o cookie aparece mascarado). O botão **Copiar** ajuda a
  mandar para a TI.

## Compilar

Pré-requisitos no Ubuntu 24.04:

```bash
sudo apt update
sudo apt install -y build-essential curl wget file pkg-config libssl-dev \
  libwebkit2gtk-4.1-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev \
  openfortivpn pkexec
# Rust (se ainda não tiver)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# Node.js 18 ou mais novo (por exemplo pelo nvm, ou: sudo apt install nodejs npm)
```

Depois, na pasta do projeto:

```bash
npm install
npm run build        # gera .deb e .AppImage em src-tauri/target/release/bundle/
```

Para desenvolver:

```bash
sudo ./scripts/instalar-helper.sh   # uma vez, instala helper e regra do polkit
npm run dev
```

Testes (o de ponta a ponta usa um gateway falso, veja `src-tauri/src/lib.rs`):

```bash
cd src-tauri && cargo test
```

## Sobre a permissão de root

Abrir um túnel (criar a interface ppp, mexer em rotas e DNS) precisa de root. O app em si roda como seu
usuário. Só o `travessia-helper`, um script bash curto e fácil de ler, roda como root, via `pkexec`:

- ele aceita só as opções `--host`, `--port`, `--realm`, `--trusted-cert`, `--no-dns` e `--no-routes`, e valida
  cada valor antes de chamar o openfortivpn;
- a regra do polkit usa `auth_admin_keep`: pede a senha de administrador e lembra por alguns minutos.

Se quiser conectar sem digitar a senha, dá para criar uma regra do polkit liberando essa ação para seu usuário.
Isso é mais cômodo, mas qualquer programa rodando como você passaria a poder abrir a VPN sem perguntar.
Exemplo (`/etc/polkit-1/rules.d/50-travessia.rules`):

```js
polkit.addRule(function(action, subject) {
  if (action.id == "app.travessia.vpn.connect" && subject.user == "SEU_USUARIO" && subject.active) {
    return polkit.Result.YES;
  }
});
```

## Estrutura

```
src/                     interface (HTML, CSS e JS puros, sem framework)
src-tauri/src/lib.rs     comandos do Tauri
src-tauri/src/vpn.rs     ciclo da conexão e leitura da saída do openfortivpn
src-tauri/src/saml.rs    servidor local que recebe o retorno do login
src-tauri/src/tls.rs     troca do id pelo cookie, com validação do certificado
src-tauri/src/profiles.rs perfis salvos em ~/.config/app.travessia.vpn/profiles.json
packaging/               helper root, regra do polkit, script pós-instalação e logo
scripts/instalar-helper.sh
```

## Limitações conhecidas

- Só SSL VPN com SAML. Usuário e senha simples ou certificado de cliente não estão na tela (o openfortivpn
  suporta, dá para acrescentar depois).
- Não tem ícone na bandeja: fechar a janela desconecta.
- Não foi testado contra um FortiGate de verdade, só contra um gateway falso que imita o login SAML.
