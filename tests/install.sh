#!/bin/bash
# install.sh with the real release, and with everything that must be refused
cd "$(dirname "$0")/.."; T=$(mktemp -d); n=0; ok() { n=$((n+1)); if ! eval "$2"; then echo "FAILED $1"; exit 1; fi; }
ok "the real release" 'ZURVAN_TO=$T/bin sh install.sh && $T/bin/zurvan version'
mkdir $T/r; cp release/latest.txt release/latest.txt.sig $T/r; try() { ZURVAN_LIST=file://$T/r/latest.txt ZURVAN_FILES=file://$T/f ZURVAN_TO=$T/no "$@" sh install.sh 2>&1; }
sed -i 's/^version .*/version 9.9.9/' $T/r/latest.txt; ok "a changed list" 'try env | grep -q "no valid signature" && [ ! -e $T/no/zurvan ]'
cp release/latest.txt $T/r; echo 00 > $T/r/latest.txt.sig; ok "a damaged signature" 'try env | grep -q "signature is damaged"'
cp release/latest.txt.sig $T/r; V=$(sed -n 's/^version //p' release/latest.txt); mkdir -p $T/f/v$V; echo evil > $T/f/v$V/zurvan-linux-x64; ok "another file" 'try env | grep -q "not the signed one" && [ ! -e $T/no/zurvan ]'
ok "another key" 'try env ZURVAN_KEYS=$(printf %064d 7) | grep -q "no valid signature"'
echo "$n checks of installing passed"
