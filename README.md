<img src="docs/icone.png" width="96" alt="">

# Travessia

**English** | [Português](README.pt-BR.md)

A lightweight desktop client (Tauri 2 + Rust + React) for the **FortiGate SSL VPN**, made for Ubuntu.
It is an independent app with its own name and look. It speaks the protocol the gateway expects and uses
[openfortivpn](https://github.com/adrienverge/openfortivpn) to open the tunnel.

> **Light on memory: Travessia uses about 56 MB of RAM.**
> No Electron and no bundled Chromium: the window uses the WebKit that Linux already has, and the rest runs in Rust.
> Measured on Ubuntu 24.04 after a day open, adding up every process of the app (PSS).

The interface follows the system language: Portuguese or English.

Travessia is not affiliated with or endorsed by Fortinet. "Fortinet", "FortiGate" and "FortiToken" are trademarks of Fortinet, Inc.

![Connected](docs/screenshots/en/connected.png)

## What it does

- **Isolated space, only in the apps you choose:** the VPN applies to a browser, a terminal or any app you open in it,
  and the rest of the computer doesn't change.
  - **Several VPNs at the same time**, even when two companies use the same IP range (`10.0.0.0/8`, for example).
  - **No leaks:** if the VPN drops, those apps can't reach the company's addresses through your normal connection.
  - The internet keeps working in it through your own connection, unless the company sends everything through the VPN.
- **"Something won't open?":** type an address and Travessia checks DNS, routes and the server port, says in plain words
  where the problem is and fixes the profile when it can.
- **Split DNS:** only the company's domains ask the VPN's DNS.
- **Session end notice:** warns 10 minutes before the gateway ends the session, if you tell it how long sessions last.
- **Three ways to log in**
  - **Company login (SSO/SAML)** in the system browser or in an app window, with no time limit for
    completing MFA.
  - **Username and password**, with an optional **verification code** (FortiToken, email or SMS).
  - **Client certificate** (PEM files), with optional passphrase and username.
- **Password stored in the system vault** (GNOME Keyring or KWallet), never on the app's disk.
- **Always connected:** if the tunnel drops, it reconnects automatically every 10 seconds.
- **Connect on open** and **start with the system**, straight to the tray.
- **Tray icon** showing the state, and connecting or disconnecting from there without opening the window.
  Closing the window leaves the VPN on.
- **Notifications** when it connects, drops or reconnects.
- **Connection details:** time connected, bytes and speed sent and received, VPN IP, DNS and interface.
- **VPN DNS through systemd-resolved**, VPN routes and the option to send all internet traffic through the tunnel.
- **Gateway's own certificate:** shows the fingerprint and lets you trust it after checking.
- **Connection log**, with a warnings filter and a copy button (the password and cookie never appear).
- **Export and import profiles** (without passwords).
- **Light or dark theme**, following the system.
- **Automatic updates** (see below).

| Profile | Username and password, light theme | Preferences |
|---|---|---|
| ![Profile](docs/screenshots/en/profile.png) | ![Password](docs/screenshots/en/password-light.png) | ![Preferences](docs/screenshots/en/preferences.png) |

_The screenshots use sample data._

## Installing on Ubuntu

Download the latest version from [Releases](https://github.com/Ferrugem-de-Minas/travessia-vpn/releases/latest).

**`.deb` package (recommended):**

```bash
sudo apt install ./Travessia_*_amd64.deb
```

It also installs `openfortivpn` and `pkexec`, and adds:

- the app at `/usr/bin/travessia-vpn` (shown in the menu as **Travessia**);
- the helper at `/usr/lib/travessia-vpn/travessia-helper`;
- the polkit rule at `/usr/share/polkit-1/actions/app.travessia.vpn.policy`.

To remove it: `sudo apt remove travessia`.

**AppImage:** it doesn't install the helper. From the project folder, run once
`sudo ./scripts/instalar-helper.sh` and `sudo apt install openfortivpn slirp4netns pkexec`.

Tested on Ubuntu 24.04. On 22.04 the repository's openfortivpn is old (1.17), but it also has
`--cookie-on-stdin`, so it should work.

## Automatic updates

Each push to `main` runs the `.github/workflows/ci.yml` workflow, which tests (including the helper, with a
fake openfortivpn), builds, signs and publishes a new version. The installed app checks for a new version when
it opens and every 5 minutes, downloads it in the background and asks before restarting, so it doesn't drop the
VPN. If you choose "Later", you get the new version when you close the app.

- **`.deb`:** the update asks for the computer's password and also updates the helper.
- **AppImage:** updates without asking for a password, but doesn't touch the helper. If a new version brings a
  new helper, the app warns you and shows the command to install it.

The version number is the `<major>.<minor>` from `tauri.conf.json` plus the workflow run number.

## Using it

1. Click **+** and fill in the name, the gateway (the same address you use today, for example
   `vpn.company.com`) and the port (many companies use 443 or 10443). You can paste the whole address with
   `https://` and port, and the app splits it.
2. Choose **how to log in**. For username and password, turn on **Ask for a verification code** if the company
   uses two-factor authentication.
3. Click **Connect**, log in (or type the password and the code) and confirm your Ubuntu password
   when the system asks.

### Using the isolated space

1. In the profile, under **Where the VPN applies**, choose **Only in the apps I choose**.
2. Connect. Under **Open in this VPN**, open the browser, a terminal or another app.
3. The browser opens with its own data folder for that VPN, so logins and history don't mix with yours.

- An app that is already open outside the VPN may just reuse that window. Travessia checks and tells you; close it and try again.
- When you disconnect, the apps still open in it lose the network, and get it back when you connect again.
- Only one VPN can cover the whole computer. The isolated ones work together with it and with each other.
- It needs `slirp4netns` for the normal internet (`apt` brings it with the `.deb`; after an automatic update, the app tells you if it is missing).

### If something goes wrong

- **SSO: the login finishes in the browser and nothing happens.** The FortiGate may not be configured to
  return the login to an external browser, or it uses another port. In **Edit > Advanced**, check the callback
  port (8020 by default, configured on the FortiGate as `saml-redirect-port`). If that doesn't help, switch to
  **App window**.
- **"Port 8020 is already in use":** close any other open VPN client.
- **"Gateway certificate not recognized":** the gateway uses the company's own certificate. Check the
  fingerprint with your IT team and click **Trust and connect**.
- **"The gateway asked for a verification code":** turn on **Ask for a verification code** in the profile.
- **Always connected with a verification code:** not possible, because each reconnection would need a new code.
- **It connects, but internal names don't resolve:** the helper passes the VPN's DNS to `resolvectl` on the
  `ppp0` interface. Check with `resolvectl status ppp0`. You can turn this off in **Advanced > Use the VPN's DNS**.
- **Password with a space at the start or end:** openfortivpn's configuration file trims those spaces.
- The **Log** shows openfortivpn's output. The **Copy** button helps you send it to your IT team.

## Using it from the terminal (MCP)

While it is open, Travessia handles requests from [Claude Code](https://claude.com/claude-code) in the terminal. Register it once:

```bash
claude mcp add --scope user travessia -- travessia-vpn mcp
```

With the AppImage, replace `travessia-vpn` with the path to the file; the **Claude** button shows the ready-made
command. Then just ask: "connect to the office VPN and tell me when it is up".

- When the app is closed, the tools say that it needs to be opened.
- It covers the whole app: profiles, connecting and disconnecting, certificates, the log, importing and exporting
  profiles, and preferences.
- **Waits for your confirmation in the Travessia window:** connecting, disconnecting, trusting a certificate, exporting
  and deleting profiles.
- **Allow one of your programs:** another program can ask to connect one VPN without confirming each time. You confirm once,
  for that profile as it is, and take it back any time in the **Claude** button. A missing password, code or browser login still waits for you.
- **You type passwords and verification codes in the app window**, never in the conversation.
- Connecting or disconnecting can interrupt the internet connection, and the conversation with Claude along with it.
- The **Claude** button shows what was done, with **Undo** for the whole request. What you changed afterwards stays
  as you left it. The history disappears when the app closes.
- Claude receives profiles, the state and the log. Passwords and cookies come as `‹hidden›`.
- Communication goes through a local socket (`$XDG_RUNTIME_DIR/travessia.sock`) that only your user can access. It
  doesn't open a network port.

The tool names and their replies to Claude are always in English. The code is in `src-tauri/src/mcp.rs` and `src/mcp/`; the tools are described in `tools.json`.

## Architecture

```
src-tauri/src/
  domain/      pure types and rules: profile (and validation), connection state, preferences
  infra/       JSON files, password vault, traffic counters in /sys, installed programs
  vpn/         SAML login, exchanging the id for the cookie (TLS), helper protocol,
               parsing of openfortivpn's output and the connection manager
  commands.rs  what the interface can call (only translates to the inner layers)
  tray.rs      tray icon and menu
  updater.rs   automatic updates
  lib.rs       app assembly: plugins, state, window events
src/           React + TypeScript interface (api/, state/, views/, components/)
packaging/     travessia-helper (runs as root), polkit rule and .deb script
scripts/       install the helper without the .deb; test the helper with a fake openfortivpn
```

The connection manager reports each state change to an observer, which updates the tray and sends
the notifications. This way the VPN's life cycle doesn't depend on the interface.

## About the root permission

Opening a tunnel (creating the ppp interface, changing routes and DNS) requires root. The app itself runs as
your user. Only `travessia-helper`, a short and easy-to-read bash script, runs as root, through `pkexec`:

- it accepts only known options and validates each value before calling openfortivpn;
- the password, code, cookie and certificate arrive through standard input, base64-encoded, and never through
  the command line (they don't show up in `ps`). Values with line breaks are refused;
- the password and code go to a configuration file in a root-only folder in `/run`. It is deleted as soon as
  openfortivpn reads it, and the folder disappears when the tunnel closes;
- the app reads the certificate files as your user and sends the contents: the helper never opens a path
  chosen in the interface;
- in the isolated space, it opens the apps you ask for as your user, never as root, inside a network namespace that
  only it can create. `slirp4netns` gives that space normal internet without touching your firewall;
- the polkit rule uses `auth_admin_keep`: it asks for the administrator password and remembers it for a few minutes.

The test `sudo ./scripts/testar-helper.sh` checks all of this with a fake openfortivpn (run it only on a
disposable machine or in a container; CI runs it on every push).

The isolated spaces are tested with real tunnels to two fake companies that share the same IP range, in a container:

```bash
docker build -t travessia-lab scripts/laboratorio
docker run --rm --privileged -v "$PWD:/src:ro" travessia-lab /src/scripts/laboratorio/testar.sh
```

If you want to connect without typing the password, you can create a polkit rule allowing this action for your
user. It is more convenient, but any program running as you could then open the VPN without
asking. Example (`/etc/polkit-1/rules.d/50-travessia.rules`):

```js
polkit.addRule(function(action, subject) {
  if (action.id == "app.travessia.vpn.connect" && subject.user == "YOUR_USER" && subject.active) {
    return polkit.Result.YES;
  }
});
```

## Building

Requirements on Ubuntu 24.04:

```bash
sudo apt install -y build-essential curl wget file pkg-config libssl-dev \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf \
  openfortivpn slirp4netns pkexec
# Rust: https://rustup.rs   Node.js 22: https://nodejs.org
```

In the project folder:

```bash
npm install
npm run tauri build      # .deb and .AppImage in src-tauri/target/release/bundle/
```

For development:

```bash
sudo ./scripts/instalar-helper.sh   # once: helper and polkit rule
npm run tauri dev
```

Tests:

```bash
npm test                                  # interface
cargo test --manifest-path src-tauri/Cargo.toml   # backend
```

The end-to-end test of the SAML login uses a fake gateway; see `src-tauri/src/vpn/e2e.rs`.
