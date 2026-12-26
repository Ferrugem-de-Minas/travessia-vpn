<img src="docs/icone.png" width="96" alt="">

# Travessia

[English](README.md) | **Português**

Cliente desktop leve (Tauri 2 + Rust + React) para a **SSL VPN de FortiGate**, feito para Ubuntu.
É um app próprio, com nome e visual próprios. Ele fala o protocolo que o gateway espera e usa o
[openfortivpn](https://github.com/adrienverge/openfortivpn) para abrir o túnel.

> **Leve na memória: o Travessia usa cerca de 56 MB de RAM.**
> Sem Electron e sem Chromium embutido: a janela usa o WebKit que o Linux já tem, e o resto roda em Rust.
> Medido no Ubuntu 24.04 depois de um dia aberto, somando todos os processos do app (PSS).

A interface segue o idioma do sistema: português ou inglês.

O Travessia não é afiliado nem endossado pela Fortinet. "Fortinet", "FortiGate" e "FortiToken" são marcas da Fortinet, Inc.

![Conectado](docs/screenshots/conectado.png)

## O que ele faz

- **Espaço isolado, só nos programas que você escolher:** a VPN vale para um navegador, um terminal ou qualquer programa
  aberto nela, e o resto do computador não muda.
  - **Várias VPNs ao mesmo tempo**, mesmo quando duas empresas usam a mesma faixa de IP (`10.0.0.0/8`, por exemplo).
  - **Sem vazamento:** se a VPN cair, esses programas não tentam chegar aos endereços da empresa pela sua conexão normal.
  - A internet continua funcionando nele pela sua conexão, a não ser que a empresa mande tudo pela VPN.
- **"Algo não abre?":** digite um endereço e o Travessia verifica DNS, rotas e a porta do servidor, diz em palavras simples
  onde está o problema e conserta o perfil quando dá.
- **DNS dividido:** só os domínios da empresa perguntam ao DNS da VPN.
- **Aviso do fim da sessão:** avisa 10 minutos antes de o gateway encerrar a sessão, se você disser quanto ela dura.
- **Três formas de entrar**
  - **Login da empresa (SSO/SAML)** no navegador do sistema ou numa janela do app, sem prazo para
    terminar o MFA.
  - **Usuário e senha**, com **código de verificação** opcional (FortiToken, e-mail ou SMS).
  - **Certificado de cliente** (arquivos PEM), com passphrase e usuário opcionais.
- **Senha guardada no cofre do sistema** (GNOME Keyring ou KWallet), nunca no disco do app.
- **Sempre conectado:** se o túnel cair, reconecta sozinho a cada 10 segundos.
- **Conectar ao abrir** e **iniciar com o sistema**, direto na bandeja.
- **Ícone na bandeja** com o estado, e conectar ou desconectar por ali sem abrir a janela.
  Fechar a janela deixa a VPN ligada.
- **Notificações** quando conecta, cai ou reconecta.
- **Detalhes da conexão:** tempo conectado, bytes e velocidade de envio e recebimento, IP na VPN,
  DNS e interface.
- **DNS da VPN pelo systemd-resolved**, rotas da VPN e a opção de mandar toda a internet pelo túnel.
- **Certificado próprio do gateway:** mostra a impressão digital e deixa confiar depois de conferir.
- **Registro** da conexão, com filtro de avisos e botão para copiar (senha e cookie nunca aparecem).
- **Exportar e importar perfis** (sem as senhas).
- **Tema claro ou escuro**, seguindo o sistema.
- **Atualização automática** (veja abaixo).

| Perfil | Usuário e senha, tema claro | Preferências |
|---|---|---|
| ![Perfil](docs/screenshots/perfil.png) | ![Senha](docs/screenshots/senha-tema-claro.png) | ![Preferências](docs/screenshots/preferencias.png) |

_As telas usam dados de exemplo._

## Instalar no Ubuntu

Baixe a versão mais nova em [Releases](https://github.com/Ferrugem-de-Minas/travessia-vpn/releases/latest).

**Pacote `.deb` (recomendado):**

```bash
sudo apt install ./Travessia_*_amd64.deb
```

Ele instala junto o `openfortivpn`, o `pkexec` e coloca:

- o app em `/usr/bin/travessia-vpn` (aparece no menu como **Travessia**);
- o helper em `/usr/lib/travessia-vpn/travessia-helper`;
- a regra do polkit em `/usr/share/polkit-1/actions/app.travessia.vpn.policy`.

Para remover: `sudo apt remove travessia`.

**AppImage:** não instala o helper. Rode uma vez, a partir da pasta do projeto,
`sudo ./scripts/instalar-helper.sh` e `sudo apt install openfortivpn slirp4netns pkexec`.

Testado para Ubuntu 24.04. No 22.04 o openfortivpn do repositório é antigo (1.17), mas também tem
`--cookie-on-stdin`, então deve funcionar.

## Atualização automática

Cada push na `main` roda o workflow `.github/workflows/ci.yml`, que testa (inclusive o helper, com um
openfortivpn falso), compila, assina e publica uma versão nova. O app instalado procura versão nova ao
abrir e a cada 5 minutos, baixa em segundo plano e pergunta antes de reiniciar, para não derrubar a VPN.
Quem escolhe "Depois" recebe a versão nova ao fechar o app.

- **`.deb`:** a atualização pede a senha do computador e atualiza também o helper.
- **AppImage:** atualiza sem pedir senha, mas não mexe no helper. Se uma versão nova trouxer um helper
  novo, o app avisa e mostra o comando para instalar.

O número da versão é o `<maior>.<menor>` do `tauri.conf.json` mais o número da execução do workflow.

## Usar

1. Clique em **+** e preencha o nome, o gateway (o mesmo endereço que você usa hoje, por exemplo
   `vpn.empresa.com.br`) e a porta (muitas empresas usam 443 ou 10443). Pode colar o endereço inteiro com
   `https://` e porta, que o app separa.
2. Escolha **como entrar**. No caso de usuário e senha, ligue **Pedir código de verificação** se a empresa
   usa 2 fatores.
3. Clique em **Conectar**, faça o login (ou digite a senha e o código) e confirme sua senha do Ubuntu
   quando o sistema pedir.

### Usando o espaço isolado

1. No perfil, em **Onde a VPN vale**, escolha **Só nos programas que eu escolher**.
2. Conecte. Em **Abrir nesta VPN**, abra o navegador, um terminal ou outro programa.
3. O navegador abre com uma pasta de dados só daquela VPN, então logins e histórico não se misturam com os seus.

- Um programa que já está aberto fora da VPN pode só reaproveitar aquela janela. O Travessia confere e avisa; feche-o e tente de novo.
- Ao desconectar, os programas ainda abertos ali ficam sem rede, e ela volta quando você conecta de novo.
- Só uma VPN pode valer para o computador inteiro. As isoladas funcionam junto com ela e entre si.
- A internet normal ali precisa do `slirp4netns` (o `apt` traz junto com o `.deb`; depois de uma atualização automática, o app avisa se faltar).

### Se algo não der certo

- **SSO: o login termina no navegador e nada acontece.** O FortiGate pode não estar configurado para
  devolver o login a um navegador externo, ou usa outra porta. Em **Editar > Avançado**, confira a porta de
  retorno (padrão 8020, configurada no FortiGate como `saml-redirect-port`). Se não resolver, troque para
  **Janela do app**.
- **"A porta 8020 já está em uso":** feche outro cliente VPN que esteja aberto.
- **"Certificado do gateway não reconhecido":** o gateway usa um certificado próprio da empresa. Confira a
  impressão digital com a TI e clique em **Confiar e conectar**.
- **"O gateway pediu um código de verificação":** ligue **Pedir código de verificação** no perfil.
- **Sempre conectado com código de verificação:** não dá, porque cada reconexão pediria um código novo.
- **Conecta, mas nomes internos não resolvem:** o helper entrega os DNS da VPN ao `resolvectl` na interface
  `ppp0`. Confira com `resolvectl status ppp0`. Dá para desligar em **Avançado > Usar o DNS da VPN**.
- **Senha com espaço no começo ou no fim:** o arquivo de configuração do openfortivpn corta esses espaços.
- O **Registro** mostra a saída do openfortivpn. O botão **Copiar** ajuda a mandar para a TI.

## Uso pelo terminal (MCP)

Enquanto está aberto, a Travessia atende pedidos do [Claude Code](https://claude.com/claude-code) do terminal. Cadastre uma vez:

```bash
claude mcp add --scope user travessia -- travessia-vpn mcp
```

No AppImage, troque `travessia-vpn` pelo caminho do arquivo; o botão **Claude** mostra o comando pronto. Depois é
só pedir: "conecte na VPN do escritório e me avise quando estiver no ar".

- Com o app fechado, as ferramentas avisam que é preciso abrir.
- Cobre o app inteiro: perfis, conectar e desconectar, certificados, registro, importar e exportar perfis e
  preferências.
- **Espera a sua confirmação na janela da Travessia:** conectar, desconectar, confiar num certificado, exportar e
  excluir perfis.
- **Autorizar um programa seu:** outro programa pode pedir para conectar uma VPN sem confirmar cada vez. Você confirma uma vez,
  para aquele perfil como está, e retira quando quiser no botão **Claude**. Senha, código ou login no navegador que faltar continua com você.
- **Senhas e códigos de verificação são digitados na janela do app**, nunca na conversa.
- Conectar ou desconectar pode interromper a internet, e a conversa com o Claude junto.
- O botão **Claude** mostra o que foi feito, com **Desfazer** para o pedido inteiro. O que você mudou depois fica
  como você deixou. O histórico some quando o app fecha.
- O Claude recebe os perfis, o estado e o registro. Senhas e cookies chegam como `‹hidden›`.
- A comunicação passa por um soquete local (`$XDG_RUNTIME_DIR/travessia.sock`) que só o seu usuário acessa. Não abre
  porta de rede.

Os nomes das ferramentas e as respostas para o Claude são sempre em inglês. O código está em `src-tauri/src/mcp.rs` e `src/mcp/`; as ferramentas estão descritas em `tools.json`.

## Arquitetura

```
src-tauri/src/
  domain/      tipos e regras puras: perfil (e validação), estado da conexão, preferências
  infra/       arquivos JSON, cofre de senhas, contadores de tráfego em /sys, programas instalados
  vpn/         login SAML, troca do id pelo cookie (TLS), protocolo do helper,
               leitura da saída do openfortivpn e o gerenciador da conexão
  commands.rs  o que a interface pode chamar (só traduz para as camadas de dentro)
  tray.rs      ícone e menu da bandeja
  updater.rs   atualização automática
  lib.rs       montagem do app: plugins, estado, eventos de janela
src/           interface em React + TypeScript (api/, state/, views/, components/)
packaging/     travessia-helper (roda como root), regra do polkit e script do .deb
scripts/       instalar o helper sem o .deb; testar o helper com um openfortivpn falso
```

O gerenciador da conexão avisa cada mudança de estado a um observador, que atualiza a bandeja e manda
as notificações. Assim o ciclo da VPN não depende da interface.

## Sobre a permissão de root

Abrir um túnel (criar a interface ppp, mexer em rotas e DNS) precisa de root. O app em si roda como seu
usuário. Só o `travessia-helper`, um script bash curto e fácil de ler, roda como root, via `pkexec`:

- ele aceita só opções conhecidas e valida cada valor antes de chamar o openfortivpn;
- senha, código, cookie e certificado chegam pela entrada padrão, codificados em base64, e nunca pela linha
  de comando (não aparecem no `ps`). Valores com quebra de linha são recusados;
- a senha e o código vão para um arquivo de configuração numa pasta só do root em `/run`. Ele é apagado
  assim que o openfortivpn o lê, e a pasta some quando o túnel fecha;
- o app lê os arquivos do certificado como seu usuário e manda o conteúdo: o helper nunca abre um caminho
  escolhido na interface;
- no espaço isolado, ele abre os programas que você pede como seu usuário, nunca como root, num network namespace que
  só ele pode criar. O `slirp4netns` dá internet normal a esse espaço sem mexer no seu firewall;
- a regra do polkit usa `auth_admin_keep`: pede a senha de administrador e lembra por alguns minutos.

O teste `sudo ./scripts/testar-helper.sh` confere tudo isso com um openfortivpn falso (só rode numa máquina
descartável ou num contêiner; o CI roda a cada push).

Os espaços isolados são testados com túneis de verdade para duas empresas falsas com a mesma faixa de IP, num contêiner:

```bash
docker build -t travessia-lab scripts/laboratorio
docker run --rm --privileged -v "$PWD:/src:ro" travessia-lab /src/scripts/laboratorio/testar.sh
```

Se quiser conectar sem digitar a senha, dá para criar uma regra do polkit liberando essa ação para seu
usuário. Isso é mais cômodo, mas qualquer programa rodando como você passaria a poder abrir a VPN sem
perguntar. Exemplo (`/etc/polkit-1/rules.d/50-travessia.rules`):

```js
polkit.addRule(function(action, subject) {
  if (action.id == "app.travessia.vpn.connect" && subject.user == "SEU_USUARIO" && subject.active) {
    return polkit.Result.YES;
  }
});
```

## Compilar

Pré-requisitos no Ubuntu 24.04:

```bash
sudo apt install -y build-essential curl wget file pkg-config libssl-dev \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf \
  openfortivpn slirp4netns pkexec
# Rust: https://rustup.rs   Node.js 22: https://nodejs.org
```

Na pasta do projeto:

```bash
npm install
npm run tauri build      # .deb e .AppImage em src-tauri/target/release/bundle/
```

Para desenvolver:

```bash
sudo ./scripts/instalar-helper.sh   # uma vez: helper e regra do polkit
npm run tauri dev
```

Testes:

```bash
npm test                                  # interface
cargo test --manifest-path src-tauri/Cargo.toml   # backend
```

O teste de ponta a ponta do login SAML usa um gateway falso; veja `src-tauri/src/vpn/e2e.rs`.
