#!/bin/sh
# Installs Zurvan on Linux:  curl -fsSL https://zurvan.guru/install.sh | sh
# It takes the newest release and checks its signature before anything is put in place. As root it goes to /usr/local/bin, else
# to ~/.local/bin. Nothing else on the computer is changed.
set -eu
die() { echo "zurvan: $1" >&2; exit 1; }
main() {
    LIST=${ZURVAN_LIST:-https://raw.githubusercontent.com/deveguru/zurvan/main/release/latest.txt}; FILES=${ZURVAN_FILES:-https://github.com/deveguru/zurvan/releases/download}; NAME=zurvan-linux-x64
    [ "$(uname -s)" = Linux ] || die "this is for Linux; for Windows see https://zurvan.guru/download"
    case $(uname -m) in x86_64|amd64) ;; *) die "there is no Zurvan for $(uname -m) yet, only for x86-64" ;; esac
    for t in curl openssl sha256sum; do command -v $t >/dev/null || die "\`$t\` is needed; install it and try again"; done
    T=$(mktemp -d); trap 'rm -rf "$T"' EXIT INT TERM; get() { curl -fsSL --proto '=https,file' --retry 3 -o "$2" "$1" || die "cannot get $1"; }
    get "$LIST" "$T/list"; get "$LIST.sig" "$T/hex"
    # the public keys of the releases, the same that `zurvan update` trusts; the prefix says "this is Ed25519"
    printf "$(tr -dc 0-9a-f < "$T/hex" | sed 's/../\\x&/g' | hex_to_octal)" > "$T/sig"; [ "$(wc -c < "$T/sig")" -eq 64 ] || die "the signature is damaged"
    good=no; for k in ${ZURVAN_KEYS:-0aff0769044a4ff7b46d48ec33a5c6f339cb7a498119c1c72dd9099ddbb77938 d4bc477b1920468ab9d655f7de55b9efa18d2447279085610618351078c3b194}; do
        printf "$(printf %s "302a300506032b6570032100$k" | sed 's/../\\x&/g' | hex_to_octal)" > "$T/key"
        if openssl pkeyutl -verify -pubin -keyform DER -inkey "$T/key" -rawin -in "$T/list" -sigfile "$T/sig" >/dev/null 2>&1; then good=yes; fi; done
    [ $good = yes ] || die "the list of the release has no valid signature (or openssl is older than 3.0); nothing was installed"
    V=$(sed -n 's/^version //p' "$T/list"); U=$(sed -n 's/^until //p' "$T/list"); [ "$(date +%s)" -lt "$U" ] || die "the list of the release is out of date"; W=$(sed -n "s/  $NAME\$//p" "$T/list"); [ ${#W} -eq 64 ] || die "the list of the release is damaged"
    echo "Zurvan $V, about 15 MB"; get "$FILES/v$V/$NAME" "$T/zurvan"; [ "$(sha256sum "$T/zurvan" | cut -d' ' -f1)" = "$W" ] || die "the file is not the signed one; nothing was installed"
    if [ -n "${ZURVAN_TO:-}" ]; then TO=$ZURVAN_TO; elif [ "$(id -u)" = 0 ]; then TO=/usr/local/bin; else TO=$HOME/.local/bin; fi
    mkdir -p "$TO"; chmod 755 "$T/zurvan"; "$T/zurvan" version >/dev/null || die "the program does not run here"; cp "$T/zurvan" "$TO/.zurvan.new"; mv "$TO/.zurvan.new" "$TO/zurvan"; echo "installed: $TO/zurvan"
    case ":$PATH:" in *":$TO:"*) ;; *) echo "add it to your path:  export PATH=\"$TO:\$PATH\"" ;; esac; echo "begin with:  zurvan new hello && zurvan run hello"
}
# `printf` of every shell knows octal numbers, but not every one knows \x
hex_to_octal() { awk 'BEGIN { for (i = 0; i < 256; i++) o[sprintf("%02x", i)] = sprintf("\\%03o", i) } { n = split($0, p, /\\x/); s = ""; for (i = 2; i <= n; i++) s = s o[p[i]]; printf "%s", s }'; }
# everything stands in a function, so a download that breaks off runs nothing
main "$@"
