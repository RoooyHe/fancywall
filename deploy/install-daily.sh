#!/bin/sh
# Upgrade an existing installation as the same non-root user.
set -eu
cd "$(dirname "$0")"
package=$(pwd)
base="$HOME/fancywall"
units="$HOME/.config/systemd/user"
test -f "$base/flowers.sqlite3"
test -f "$base/admin.env"
test -f "$units/fancywall.service"
test -f "$units/fancywall.timer"
test "$package" != "$base"
sha256sum -c SHA256SUMS
backup=$(mktemp -d "$base/before-daily.XXXXXX")
cp "$base/flower-admin" "$base/fancywall-pi" "$units/fancywall.timer" "$backup/"
echo "Backup: $backup"
restore_db() {
    python3 - "$1" "$2" <<'PY'
import sqlite3,sys
with sqlite3.connect(sys.argv[1]) as src,sqlite3.connect(sys.argv[2]) as dst:
    src.backup(dst)
PY
}
changed=no
finish() {
    status=$?
    trap - EXIT
    if [ "$changed" = yes ] && [ "$status" -ne 0 ]; then
        echo "Upgrade failed. Restoring $backup" >&2
        systemctl --user stop flower-admin.service fancywall.timer
        for bin in fancywall-pi flower-admin; do
            install -m755 "$backup/$bin" "$base/$bin"
        done
        install -m644 "$backup/fancywall.timer" "$units/fancywall.timer"
        restore_db "$backup/flowers.sqlite3" "$base/flowers.sqlite3"
        systemctl --user daemon-reload
    fi
    systemctl --user start flower-admin.service fancywall.timer
    exit "$status"
}
trap finish EXIT
systemctl --user stop fancywall.timer flower-admin.service
while systemctl --user is-active --quiet fancywall.service || [ "$(systemctl --user show -p ActiveState --value fancywall.service)" = activating ]; do sleep 1; done
restore_db "$base/flowers.sqlite3" "$backup/flowers.sqlite3"
restore_db "$backup/flowers.sqlite3" "$backup/candidate.sqlite3"
export FLOWER_ASSET_ROOT="$base"
export FLOWER_DB="$backup/candidate.sqlite3"
install -m755 fancywall-pi "$base/fancywall-pi.new"
python3 - <<'PY'
import sqlite3,os
with sqlite3.connect(os.environ['FLOWER_DB']) as db:
    if 'daily' not in {row[1] for row in db.execute('PRAGMA table_info(frame_preferences)')}:
        db.execute('ALTER TABLE frame_preferences ADD COLUMN daily INTEGER NOT NULL DEFAULT 0 CHECK(daily IN (0,1))')
    db.execute("INSERT INTO frame_preferences(id,mode,layout,daily) VALUES(1,'seasonal','bouquet',1) ON CONFLICT(id) DO UPDATE SET mode='seasonal',layout='bouquet',daily=1")
    db.execute("INSERT INTO panel_options(id,brightness,contrast,native,hour) VALUES(1,0,0,0,8) ON CONFLICT(id) DO UPDATE SET hour=8")
PY
"$base/fancywall-pi.new" --preview "$backup/daily.png"
changed=yes
restore_db "$FLOWER_DB" "$base/flowers.sqlite3"
unset FLOWER_DB
for bin in fancywall-pi flower-admin; do
    install -m755 "$bin" "$base/$bin.new"
    mv "$base/$bin.new" "$base/$bin"
done
install -m644 fancywall.timer "$units/fancywall.timer"
systemctl --user daemon-reload
cd "$base"
./fancywall-pi --refresh
changed=no
systemctl --user enable --now flower-admin.service fancywall.timer
systemctl --user list-timers fancywall.timer
