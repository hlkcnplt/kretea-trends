# Deploy

Runs Postgres, the API and Caddy (automatic HTTPS) on one small VM, e.g. an AWS Lightsail
1 GB instance. The worker stays on a machine with the local LLM and posts to the API.

```bash
sudo bash deploy/bootstrap.sh          # swap, Docker, clone to /opt/kretea-trends
cd /opt/kretea-trends/deploy
cp .env.example .env && nano .env      # API_HOST, POSTGRES_PASSWORD, KRETEA_AUTH_SECRET
sudo docker compose up -d --build
```

Update: `git pull && sudo docker compose up -d --build`.

The API creates its tables on first start (Hibernate `ddl-auto=update`). To restore a dump instead:

```bash
sudo docker compose exec -T postgres psql -U kretea -d kreteatrends < dump.sql
```
