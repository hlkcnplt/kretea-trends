#!/bin/sh
# Runs inside the `backup` service: dumps the database every night at 03:00 UTC
# into /backups (deploy/backups on the VM) and keeps the newest 7 dumps.
# `sh /backup.sh now` takes a single dump immediately and exits.
set -eu

KEEP=7

backup() {
  file="/backups/kreteatrends-$(date -u +%Y%m%d-%H%M%S).sql.gz"
  if pg_dump --no-owner -h postgres -U "$PGUSER" -d "$PGDATABASE" | gzip > "$file.tmp"; then
    mv "$file.tmp" "$file"
    echo "backup: wrote $file ($(du -h "$file" | cut -f1))"
  else
    rm -f "$file.tmp"
    echo "backup: pg_dump failed" >&2
  fi
  ls -1t /backups/kreteatrends-*.sql.gz 2>/dev/null | tail -n +$((KEEP + 1)) | xargs -r rm -f
}

if [ "${1:-}" = "now" ]; then
  backup
  exit 0
fi

while :; do
  now=$(date -u +%s)
  wait=$(( (86400 + 3 * 3600 - now % 86400) % 86400 ))
  [ "$wait" -eq 0 ] && wait=86400
  echo "backup: next run in ${wait}s"
  sleep "$wait"
  backup
done
