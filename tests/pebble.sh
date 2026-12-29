#!/bin/bash
# gate.py with Pebble, the authority that Let's Encrypt has for tests: pebble.sh ZURVAN. Needs docker.
set -x; cd "$(dirname "$0")/.."; Z=$1
docker run -d --name dns --network host ghcr.io/letsencrypt/pebble-challtestsrv:latest -http01 "" -https01 "" -tlsalpn01 "" -doh "" -defaultIPv6 "" -defaultIPv4 127.0.0.1 || exit 1
docker run -d --name pebble --network host -e PEBBLE_VA_NOSLEEP=1 ghcr.io/letsencrypt/pebble:latest -config test/config/pebble-config.json -strict -dnsserver 127.0.0.1:8053 || exit 1
sleep 2; docker logs dns | tail -3; docker logs pebble | tail -3; docker cp pebble:/test/certs/pebble.minica.pem ca.pem || { docker export pebble | tar t | grep -i minica; exit 1; }
for i in $(seq 30); do curl -s --cacert ca.pem https://localhost:14000/dir && break; sleep 1; done
ZURVAN_ACME_CA=$PWD/ca.pem python3 tests/gate.py "$Z" pebble; r=$?; [ $r = 0 ] || docker logs pebble 2>&1 | tail -15; exit $r
