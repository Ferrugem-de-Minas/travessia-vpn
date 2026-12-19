#!/bin/sh
# Garante dono e permissões do helper que roda como root.
set -e
if [ -f /usr/lib/travessia-vpn/travessia-helper ]; then
    chown root:root /usr/lib/travessia-vpn/travessia-helper
    chmod 0755 /usr/lib/travessia-vpn/travessia-helper
fi
exit 0
