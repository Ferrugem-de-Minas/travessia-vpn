# Two fake companies with the same private network, to test the helper with real tunnels.
FROM ubuntu:24.04
RUN apt-get update && apt-get install -y --no-install-recommends \
    openfortivpn ppp iproute2 iputils-ping python3 slirp4netns openssl curl dnsmasq-base procps ca-certificates
