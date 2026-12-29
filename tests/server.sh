#!/bin/bash
# Services on a real Linux with systemd, as root, on a computer that may be thrown away: server.sh ZURVAN
set -u; HERE=$(cd "$(dirname "$0")" && pwd); Z=$(realpath "$1"); D=$(mktemp -d); cd "$D"; n=0; ok() { n=$((n+1)); if ! eval "$2"; then echo "FAILED $1"; journalctl -n 30 --no-pager -o cat; exit 1; fi; }
install -m 755 "$Z" /usr/local/bin/zurvan; Z=/usr/local/bin/zurvan; $Z new shop --with blog,shop >/dev/null
ok "a site as a service" '$Z service add shop --port 8100 | grep -q "runs on http://127.0.0.1:8100"'
ok "it answers" 'curl -sf http://127.0.0.1:8100/shop >/dev/null'; ok "it has no rights" '[ "$(grep CapEff /proc/$(systemctl show -p MainPID --value zurvan-app-shop)/status | cut -f2)" = 0000000000000000 ]'
ok "nobody reads its data" '! sudo -u nobody ls /var/lib/private/zurvan/shop 2>/dev/null'; ok "a backup" '$Z service backup shop | grep -q "\.db"'; ok "back to it" '$Z service restore shop | grep -q "is back at"'
P=/var/lib/private/zurvan/shop; systemctl stop zurvan-app-shop; mv $P/site.db $P/real.db; echo secret > /root/secret.db; chmod 600 /root/secret.db; ln -s /root/secret.db $P/site.db
ok "a link out of the folder is not copied" '! $Z service backup shop 2>/dev/null'; ok "nor written through" '! $Z service restore shop 2>/dev/null; [ "$(cat /root/secret.db)" = secret ]'; rm $P/site.db; mv $P/real.db $P/site.db; systemctl start zurvan-app-shop; sleep 1
ok "no half copies stay" '! ls -A $P /var/backups/zurvan/shop | grep -qE "part|zurvan-"'; ok "the owner stays" '[ "$(stat -c %u $P/site.db)" = "$(stat -c %u $P)" ]'
mkdir bad; echo 'fn main() { panic("broken") }' > bad/main.zur; ok "a broken version is taken back" '$Z service add bad --name shop 2>&1 | grep -q "the one before runs again"'; ok "and the old one works" 'curl -sf http://127.0.0.1:8100/shop >/dev/null'
for x in '../x' 'a;b' ssh cron; do ok "$x is no service of ours" '! $Z service stop "$x" 2>/dev/null'; done; ok "ssh and cron were left alone" 'systemctl is-active cron >/dev/null'
ok "the terms come first" '$Z service online shop shop.example.com 2>&1 | grep -q -- --agree'; ok "no strange domains" '! $Z service online shop "a b" --agree 2>/dev/null'
ok "the panel" '$Z panel --port 8200 | grep -q "ssh -L 8200"'; ok "it wants an account" '[ "$(curl -s -o /dev/null -w %{redirect_url} http://127.0.0.1:8200/server)" = http://127.0.0.1:8200/login ]'; ok "others cannot reach the helper" '! sudo -u nobody python3 -c "import socket;socket.socket(socket.AF_UNIX).connect(\"/run/zurvan/helper.sock\")" 2>/dev/null'
ask() { python3 - "$1" <<'PY'
import socket,sys; s=socket.socket(socket.AF_UNIX); s.connect('/run/zurvan/helper.sock'); s.sendall(sys.argv[1].encode()+b'\n'); print(s.makefile().readline())
PY
}
ok "the helper knows its sites" 'ask "{\"do\":\"state\"}" | grep -q "\"name\":\"shop\""'; ok "and nothing else" 'ask "{\"do\":\"stop\",\"name\":\"ssh\"}" | grep -q "\"ok\":false"'; ok "it wrote that down" 'grep -q "\"name\":\"ssh\"" /var/log/zurvan-helper.log'
ok "files, database, domains and settings in the panel, and no way out of a site's folder" 'python3 "$HERE/panel.py" $Z shop'
ok "the panel goes" '$Z panel remove >/dev/null && ! systemctl is-active zurvan-helper >/dev/null'; ok "the site goes, its data stays" '$Z service remove shop >/dev/null && [ -f /var/lib/private/zurvan/shop/site.db ]'
echo "$n checks of the server passed"
