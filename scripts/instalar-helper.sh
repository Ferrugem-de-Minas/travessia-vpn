#!/bin/bash
# Instala só o helper e a regra do polkit, sem o pacote .deb.
# Útil para rodar o app em modo de desenvolvimento (npm run dev).
#   sudo ./scripts/instalar-helper.sh
#   sudo ./scripts/instalar-helper.sh --remover
set -euo pipefail
[ "$(id -u)" -eq 0 ] || { echo "Rode com sudo."; exit 1; }
here="$(cd "$(dirname "$0")/.." && pwd)"
if [ "${1:-}" = "--remover" ]; then
    rm -f /usr/lib/travessia-vpn/travessia-helper /usr/share/polkit-1/actions/app.travessia.vpn.policy
    rmdir /usr/lib/travessia-vpn 2>/dev/null || true
    echo "Helper removido."
    exit 0
fi
install -D -o root -g root -m 0755 "$here/packaging/travessia-helper" /usr/lib/travessia-vpn/travessia-helper
install -D -o root -g root -m 0644 "$here/packaging/app.travessia.vpn.policy" /usr/share/polkit-1/actions/app.travessia.vpn.policy
echo "Helper instalado em /usr/lib/travessia-vpn/travessia-helper"
