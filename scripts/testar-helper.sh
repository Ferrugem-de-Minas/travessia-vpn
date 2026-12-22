#!/bin/bash
# Testa o travessia-helper com um openfortivpn falso. Precisa de root, porque o helper exige.
# Roda num contêiner ou numa máquina descartável (o CI usa o runner do GitHub):
#   sudo ./scripts/testar-helper.sh
# Recusa rodar se já existir um openfortivpn de verdade instalado.
set -u
# O helper fecha a entrada quando recusa; escrever nela depois não pode derrubar o teste.
trap "" PIPE
[ "$(id -u)" -eq 0 ] || { echo "Rode como root (sudo)."; exit 1; }
here="$(cd "$(dirname "$0")/.." && pwd)"
HELPER="$here/packaging/travessia-helper"
FAKE=/usr/bin/openfortivpn
MARK="# openfortivpn-falso-do-travessia"
if [ -e "$FAKE" ] && ! grep -q "$MARK" "$FAKE"; then
    echo "Já existe um openfortivpn de verdade em $FAKE; não vou substituir." >&2
    exit 1
fi
T="$(mktemp -d)"; REC="$T/rec"; mkdir -p "$REC"
cleanup() { rm -rf "$T"; [ -f "$FAKE" ] && grep -q "$MARK" "$FAKE" && rm -f "$FAKE"; }
trap cleanup EXIT

# O falso guarda o que recebeu e finge um túnel até receber TERM.
cat > "$FAKE" <<FAKEEOF
#!/bin/bash
$MARK
rec="$REC"
printf '%s\n' "\$@" > "\$rec/args"
conf=""; prev=""
for a in "\$@"; do [ "\$prev" = "-c" ] && conf="\$a"; prev="\$a"; done
[ -n "\$conf" ] && cp "\$conf" "\$rec/config" && echo "\$conf" > "\$rec/config-path"
for a in "\$@"; do case "\$a" in --user-cert=*) cp "\${a#--user-cert=}" "\$rec/cert.pem" ;; esac; done
cat > "\$rec/stdin"
trap 'echo "INFO:   Closed connection to gateway."; exit 0' TERM
echo "INFO:   Connected to gateway."
echo "INFO:   Got addresses: [10.1.2.3], ns [10.0.0.53, 0.0.0.0]"
echo "INFO:   Interface ppp0 is UP."
echo "INFO:   Tunnel is up and running."
while true; do sleep 0.1; done
FAKEEOF
chmod 755 "$FAKE"

fails=0
ok()   { echo "  ok   $1"; }
bad()  { echo "  FALHOU $1"; fails=$((fails + 1)); }
check() { if eval "$2"; then ok "$1"; else bad "$1"; fi; }
b64()  { printf '%s' "$1" | base64 -w0; }

# Roda o helper; manda a entrada, espera o túnel (ou o fim) e manda "stop".
run() {
    local input="$1"; shift
    rm -rf "$REC"/*; rm -f "$T/in"; mkfifo "$T/in"
    "$HELPER" "$@" < "$T/in" > "$T/out" 2>&1 &
    local hp=$!
    exec 7>"$T/in"
    printf '%s' "$input" >&7
    for _ in $(seq 1 50); do
        grep -q "Tunnel is up" "$T/out" && break
        kill -0 "$hp" 2>/dev/null || break
        sleep 0.1
    done
    sleep 0.3
    conf_alive=no
    [ -f "$REC/config-path" ] && [ -e "$(cat "$REC/config-path")" ] && conf_alive=yes
    echo stop >&7 2>/dev/null; exec 7>&-
    wait "$hp"; rc=$?
}

echo "versão do protocolo"
check "imprime 3" '[ "$("$HELPER" version)" = 3 ]'

echo "usuário e senha com código"
run "password $(b64 'se cret=#1')"$'\n'"otp $(b64 123456)"$'\n'"end"$'\n' \
    connect --host vpn.ex.com --port 10443 --username 'EMPRESA\maria' --persistent 10
check "saiu com 0" '[ "$rc" -eq 0 ]'
check "usuário no argumento" 'grep -qx -- "--username=EMPRESA\\\\maria" "$REC/args"'
check "reconexão" 'grep -qx -- "--persistent=10" "$REC/args"'
check "senha no arquivo, não no argumento" 'grep -qx "password = se cret=#1" "$REC/config" && ! grep -q "se cret" "$REC/args"'
check "código no arquivo" 'grep -qx "otp = 123456" "$REC/config"'
check "arquivo some depois de lido" '[ "$conf_alive" = no ]'
check "sem cookie" '! grep -q cookie-on-stdin "$REC/args"'
check "pasta temporária removida" '[ -z "$(ls -d /run/travessia.* 2>/dev/null)" ]'

echo "SAML (cookie)"
run "cookie $(b64 'SVPNCOOKIE=Abc%2Fdef==')"$'\n'"end"$'\n' connect --host vpn.ex.com --port 443 --realm colab
check "saiu com 0" '[ "$rc" -eq 0 ]'
check "cookie pela entrada" '[ "$(cat "$REC/stdin")" = "Abc%2Fdef==" ]'
check "lê cookie da entrada" 'grep -qx -- "--cookie-on-stdin" "$REC/args" && grep -qx -- "--realm=colab" "$REC/args"'

echo "certificado de cliente"
pem=$'-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n'
run "cert $(b64 "$pem")"$'\n'"key $(b64 "${pem//CERTIFICATE/PRIVATE KEY}")"$'\n'"pempass $(b64 frase)"$'\n'"end"$'\n' \
    connect --host vpn.ex.com --port 443 --half-internet-routes
check "saiu com 0" '[ "$rc" -eq 0 ]'
check "certificado entregue" 'diff -q <(printf "%s" "$pem") "$REC/cert.pem" >/dev/null'
check "passphrase no arquivo" 'grep -qx "pem-passphrase = frase" "$REC/config"'
check "meia internet" 'grep -qx -- "--half-internet-routes=1" "$REC/args"'

echo "recusas (o openfortivpn não pode nem ser chamado)"
refuse() {
    local what="$1" input="$2"; shift 2
    run "$input" "$@"
    check "$what" '[ "$rc" -eq 2 ] && [ ! -e "$REC/args" ]'
}
refuse "quebra de linha na senha" "password $(b64 $'x\nhost = mau.ex.com')"$'\n'"end"$'\n' connect --host vpn.ex.com --username maria
refuse "usuário com shell" "password $(b64 x)"$'\n'"end"$'\n' connect --host vpn.ex.com --username 'x;id'
refuse "senha sem usuário" "password $(b64 x)"$'\n'"end"$'\n' connect --host vpn.ex.com
refuse "certificado sem chave" "cert $(b64 "$pem")"$'\n'"end"$'\n' connect --host vpn.ex.com
refuse "chave que não é PEM" "cert $(b64 "$pem")"$'\n'"key $(b64 qualquer)"$'\n'"end"$'\n' connect --host vpn.ex.com
refuse "segredo desconhecido" "host $(b64 x)"$'\n'"end"$'\n' connect --host vpn.ex.com
refuse "valor fora do base64" "password a;b"$'\n'"end"$'\n' connect --host vpn.ex.com --username maria
refuse "sem credenciais" "end"$'\n' connect --host vpn.ex.com
refuse "entrada sem end" "password $(b64 x)"$'\n' connect --host vpn.ex.com --username maria
refuse "opção estranha" "end"$'\n' connect --host vpn.ex.com --pppd-plugin=/tmp/x.so
refuse "host com barra" "end"$'\n' connect --host 'vpn/../x'
refuse "reconexão absurda" "password $(b64 x)"$'\n'"end"$'\n' connect --host vpn.ex.com --username m --persistent 99999
check "nada sobrou em /run" '[ -z "$(ls -d /run/travessia.* 2>/dev/null)" ]'

echo
if [ "$fails" -eq 0 ]; then echo "Tudo certo."; else echo "$fails falha(s)."; exit 1; fi
