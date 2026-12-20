# Deploy

Runs Postgres, the API and Caddy (automatic HTTPS) on one small VM, e.g. an AWS Lightsail
1 GB instance. The worker stays on a machine with the local LLM and posts to the API.

```bash
sudo bash deploy/bootstrap.sh          # swap, Docker, clone to /opt/kretea-trends
cd /opt/kretea-trends/deploy
cp .env.example .env && nano .env      # API_HOST, POSTGRES_PASSWORD, KRETEA_AUTH_SECRET
sudo docker compose up -d --build
```

Update: `git pull && sudo docker compose up -d --build`. `sudo docker compose ps` shows the API as `healthy` once `/health` answers (allow up to 2 minutes after a start).

After a change to `Caddyfile`, run `sudo docker compose up -d --force-recreate caddy`: `git pull` replaces the file, and the container keeps reading the old one through its bind mount.

The API creates its tables on first start (Hibernate `ddl-auto=update`). To restore a dump instead:

```bash
sudo docker compose exec -T postgres psql -U kretea -d kreteatrends < dump.sql
```

## Backups

The `backup` service runs `pg_dump` every night at 03:00 UTC and writes gzipped dumps to
`deploy/backups/` on the VM, keeping the newest 7 (a few MB at most). Logs:
`sudo docker compose logs backup`.

```bash
sudo docker compose exec backup sh /backup.sh now          # take a dump right away
ls -lh backups/                                             # list dumps
gunzip -c backups/kreteatrends-YYYYMMDD-HHMMSS.sql.gz \
  | sudo docker compose exec -T postgres psql -U kretea -d kreteatrends   # restore
```

Restore into an empty database (e.g. a fresh volume) so existing rows do not conflict.
Dumps live on the same disk as the database: copy one off the VM now and then
(`scp` it home) if the data matters.
