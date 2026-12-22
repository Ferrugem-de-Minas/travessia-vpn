#!/bin/bash
# End-to-end test of the isolated spaces, with real PPP tunnels, in a disposable container:
#   docker build -t travessia-lab scripts/laboratorio
#   docker run --rm --privileged -v "$PWD:/src:ro" travessia-lab /src/scripts/laboratorio/testar.sh
# Never run it directly on your computer: it creates network namespaces and a user.
set -u
[ -e /.dockerenv ] || { echo "Run it in a container."; exit 1; }
mount --make-rshared /   # as systemd does on a real computer
HELPER=/src/packaging/travessia-helper; LAB=/src/scripts/laboratorio
T="$(mktemp -d)"; chmod 755 "$T"; cd "$T" || exit 1
userdel -r ubuntu 2>/dev/null; useradd -m -u 1000 ana || exit 1
fails=0
check() { if eval "$2"; then echo "  ok   $1"; else echo "  FAILED $1"; fails=$((fails + 1)); fi; }
b64() { printf '%s' "$1" | base64 -w0; }

# Each company: its own network, 10.77.0.1 inside, and a web page that says which one it is.
openssl req -x509 -newkey rsa:2048 -nodes -keyout key.pem -out cert.pem -days 2 -subj /CN=lab 2>/dev/null
DIGEST="$(openssl x509 -in cert.pem -outform der | sha256sum | cut -d' ' -f1)"
company() { # name number mode
    ip netns add "$1"; ip link add "v$1" type veth peer name eth0 netns "$1"
    ip addr add "192.0.2.$(($2 * 4 + 1))/30" dev "v$1"; ip link set "v$1" up
    ip -n "$1" addr add "192.0.2.$(($2 * 4 + 2))/30" dev eth0; ip -n "$1" link set eth0 up; ip -n "$1" link set lo up
    ip -n "$1" addr add 10.77.0.1/32 dev lo
    mkdir "$1"; echo "company $1" > "$1/index.html"
    ip netns exec "$1" python3 $LAB/gateway-falso.py 10443 cert.pem key.pem "$3" 10.77.0.1 10.77.9.2 > "$1.log" 2>&1 &
    (cd "$1" && ip netns exec "$1" python3 -m http.server 80 >/dev/null 2>&1) &
    ip netns exec "$1" dnsmasq -k -C /dev/null --no-resolv --no-hosts --pid-file= --user=root --address=/intranet.corp.test/10.77.0.1 >/dev/null 2>&1 &
}
company alfa 1 split; company beta 2 full
mkdir out; echo "open internet" > out/index.html
ip addr add 203.0.113.9/32 dev lo   # stands for a site on the internet
echo "203.0.113.9 site.test" >> /etc/hosts   # http.server looks its own name up when it starts
(cd out && python3 -m http.server 80 --bind 203.0.113.9 >/dev/null 2>&1) &
sleep 1.5
before="$(ip route; cat /etc/resolv.conf)"
mounts() { awk '{print $5}' /proc/self/mountinfo | grep -v /run/netns/trv- | sort; }
mounts_before="$(mounts)"

start() { # name gateway-ip fd options...
    local name="$1" ip="$2" fd="$3"; shift 3
    mkfifo "$name.in"
    PKEXEC_UID=1000 $HELPER connect --host "$ip" --port 10443 --username maria --trusted-cert "$DIGEST" "$@" < "$name.in" > "$name.out" 2>&1 &
    eval "${name}_pid=$!"; eval "exec $fd>$name.in"
    printf 'password %s\nend\n' "$(b64 segredo)" >&"$fd"
}
up() { for _ in $(seq 1 150); do grep -q "Tunnel is up" "$1.out" && return 0; sleep 0.1; done; echo "--- $1"; cat "$1.out" "$2.log"; exit 1; }
# Runs a command in the space the way the app does, and shows its output.
inside() { # fd command
    rm -f "$T/res" ; install -o ana -m 644 /dev/null "$T/res"
    echo "run a:$(b64 bash) a:$(b64 -c) a:$(b64 "{ $2
 } > $T/res 2>&1; echo END >> $T/res") e:$(b64 PATH=/usr/bin:/bin) e:$(b64 "MARK=a b")" >&"$1"
    for _ in $(seq 1 100); do grep -q '^END' "$T/res" 2>/dev/null && break; sleep 0.1; done
    sed '/^END$/d' "$T/res"
}
get='curl -s --max-time 4'

echo "two companies at once, same private network"
start A 192.0.2.6 7 --isolated aaa --direct-internet
start B 192.0.2.10 8 --isolated bbb --direct-internet
check "alfa connects" "up A alfa"
check "beta connects" "up B beta"
check "alfa by name reaches alfa" '[ "$(inside 7 "$get http://intranet.corp.test/")" = "company alfa" ]'
check "beta by name reaches beta" '[ "$(inside 8 "$get http://intranet.corp.test/")" = "company beta" ]'
check "short name uses the company domain" '[ "$(inside 7 "$get http://intranet/")" = "company alfa" ]'
check "split tunnel: the internet goes outside" '[ "$(inside 7 "$get http://203.0.113.9/")" = "open internet" ]'
check "full tunnel: nothing goes outside" '[ -z "$(inside 8 "$get http://203.0.113.9/")" ]'
check "the computer does not reach the company" '! $get http://10.77.0.1/ >/dev/null'
check "routes and DNS of the computer unchanged" '[ "$(ip route; cat /etc/resolv.conf)" = "$before" ]'
check "mounts of the computer unchanged" '[ "$(mounts)" = "$mounts_before" ]'
check "programs run as the user, without privileges" '[ "$(inside 7 "id -u; grep CapEff /proc/self/status | cut -f2")" = "1000
0000000000000000" ]'
check "variables arrive whole" '[ "$(inside 7 "echo \$MARK")" = "a b" ]'
check "traffic is counted" 'sleep 2; grep -qE "^travessia-stats [1-9][0-9]* [1-9]" A.out'

echo "the tunnel drops with a program open"
inside 7 "setsid sleep 60 >/dev/null 2>&1 &" >/dev/null
echo stop >&7; exec 7>&-; wait "$A_pid"
check "the space stays while a program is open" '[ -e /run/netns/trv-1000-aaa ]'
check "that program has no network at all" '! ip netns exec trv-1000-aaa $get http://203.0.113.9/ && ! ip netns exec trv-1000-aaa $get http://10.77.0.1/'
check "beta keeps working" '[ "$(inside 8 "$get http://intranet.corp.test/")" = "company beta" ]'
rm A.in; start A 192.0.2.6 7 --isolated aaa
check "reconnects into the same space" "up A alfa"
check "the company is back" '[ "$(inside 7 "$get http://intranet.corp.test/")" = "company alfa" ]'
check "without direct internet, only the company" '[ -z "$(inside 7 "$get http://203.0.113.9/")" ]'
pkill -u ana sleep
echo stop >&7; exec 7>&-; wait "$A_pid"

echo "lost tunnel does not leak"
start C 192.0.2.6 9 --isolated ccc --direct-internet --persistent 10
check "connects" "up C alfa"
pkill -f 'gateway-falso.py 10443 cert.pem key.pem split'; sleep 2
check "company addresses are unreachable, not sent outside" '! ip -n trv-1000-ccc link show type ppp | grep -q ppp && ! ip -n trv-1000-ccc route get 10.77.0.1 >/dev/null 2>&1 && ip -n trv-1000-ccc route get 203.0.113.9 | grep -q tap0'
exec 9>&-; wait "$C_pid"
echo stop >&8; exec 8>&-; wait "$B_pid"
check "nothing is left behind" '[ -z "$(ls -d /run/netns/trv-* /etc/netns/trv-* /run/travessia.* 2>/dev/null)" ] && ! pgrep slirp4netns >/dev/null'

echo "split DNS on the whole computer"
# Stand-ins that record what the helper asks systemd-resolved.
mkdir -p /run/systemd/resolve; touch /run/systemd/resolve/stub-resolv.conf
printf '#!/bin/sh\necho "$@" >> %s/resolvectl.log\n' "$T" > /usr/bin/resolvectl; printf '#!/bin/sh\nexit 0\n' > /usr/bin/systemctl
chmod +x /usr/bin/resolvectl /usr/bin/systemctl
start D 192.0.2.10 7 --no-routes --split-dns --dns-domain extra.test
check "connects" "up D beta"; sleep 0.3
check "only the company domains go to the VPN" 'grep -qE "^domain ppp[0-9]+ extra.test corp.test$" resolvectl.log && grep -qE "^default-route ppp[0-9]+ no$" resolvectl.log'
echo stop >&7; exec 7>&-; wait "$D_pid"

echo "refusals"
refuse() { local what="$1"; shift; env "$@" $HELPER connect --host x.test --isolated aaa </dev/null >/dev/null 2>&1; rc=$?; check "$what" '[ "$rc" -eq 2 ]'; }
refuse "root cannot own a space" PKEXEC_UID=0
refuse "without a user" -u PKEXEC_UID
check "strange id" '! PKEXEC_UID=1000 $HELPER connect --host x.test --isolated ../x </dev/null >/dev/null 2>&1'
[ "$fails" -eq 0 ] && echo "All good." || { echo "$fails failure(s)."; exit 1; }
