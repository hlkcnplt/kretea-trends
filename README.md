# kretea-trends

A headless data engine that scrapes, analyzes, and serves design trends. Powers the trends feed at `https://trends.kretea.com`.

## How it works

Three services work together:

| Service | Stack | Role |
|---|---|---|
| `api-rs` | Rust on AWS Lambda (arm64) | Production API: ingests, stores and serves trend data via REST |
| DynamoDB | AWS, provisioned within the always-free tier | Production storage |
| `worker` | Node.js 20, Puppeteer | Scrapes Awwwards, Dribbble, and Behance on a 24h schedule |
| `api` + Postgres | Java 17, Spring Boot 3, PostgreSQL 17 | The original API; kept for local development and self-hosting with `deploy/` |

The worker scrapes visual sources, runs each image through a local LLM (via an OpenAI-compatible endpoint like LM Studio or Ollama) to extract style tags and dominant colors, then POSTs results to the API.

## API Endpoints

```
POST /v1/trends/ingest     — Worker → API. Requires X-KRETEA-AUTH header.
GET  /v1/trends            — Paginated trend list. Supports ?page=&size=
GET  /v1/trends/search     — Case-insensitive word-prefix match on style tags ("red" matches "Dark-Red", not "Bored"). Requires ?tag=, supports ?page=&size=
GET  /v1/trends/exists     — Worker → API. ?sourceUrl=... → {"exists": true|false}. Requires X-KRETEA-AUTH.
```

`page` must be >= 0 and `size` between 1 and 100, otherwise the API answers 400. The worker calls `/exists` before the (costly) AI step and skips items that are already stored; if the call fails or the API is older, it falls back to ingesting as before.

## Deployment

Production is serverless and costs nothing at this scale: the Rust API in [`api-rs/`](api-rs) runs
on AWS Lambda behind a Function URL, with data in one DynamoDB table whose provisioned capacity sits
inside the always-free limits (it throttles instead of billing). Everything is defined in
CloudFormation in [`deploy/aws/`](deploy/aws/README.md). The worker runs on a separate machine next
to the local LLM and posts to the public API.

[`deploy/`](deploy/README.md) still holds a Docker Compose stack (Postgres, the Java API, Caddy and
nightly backups) for anyone who wants to self-host on one VM.

## Running locally

**Prerequisites:** Docker, Docker Compose

```bash
# Copy and fill in secrets
cp worker/.env.example worker/.env

# Start everything
docker compose up --build
```

The API will be available at `http://localhost:8080`.

### Worker only (no Docker)

```bash
cd worker
cp .env.example .env   # edit as needed
npm install
npm run dev
```

The worker requires a running local LLM server (e.g. LM Studio at `http://127.0.0.1:1234`) and the Spring Boot API.

## Environment variables

### Worker (`worker/.env`)

| Variable | Description | Default |
|---|---|---|
| `API_URL` | Full ingest endpoint URL | — |
| `KRETEA_AUTH_SECRET` | Shared secret for the API | — |
| `SCHEDULE_INTERVAL_MS` | Scrape interval in ms | `86400000` (24h) |
| `AI_MODEL_URL` | Base URL of the LLM server | `http://127.0.0.1:1234` |
| `AI_MODEL_NAME` | Model identifier | — |
| `AI_API_KEY` | API key (`no-key` for local) | `no-key` |
| `DRY_RUN` | `true` to skip API calls (API_URL/secret then optional) | `false` |

`API_URL` and `KRETEA_AUTH_SECRET` are required unless `DRY_RUN=true`; the worker exits with a clear message otherwise.

### API (environment; in production set via `deploy/.env`)

| Variable | Description |
|---|---|
| `SPRING_DATASOURCE_URL` | PostgreSQL JDBC URL |
| `SPRING_DATASOURCE_USERNAME` | DB user |
| `SPRING_DATASOURCE_PASSWORD` | DB password |
| `KRETEA_AUTH_SECRET` | Shared secret (must match worker) |
| `SPRING_PROFILES_ACTIVE` | `local` or `prod` |
| `CORS_ALLOWED_ORIGIN` | Allowed browser origin outside `prod` (default `http://localhost:3000`) |
| `RATE_LIMIT_CAPACITY` / `RATE_LIMIT_MINUTES` | GET requests allowed per IP per window (default 100 / 1) |

## Tests

```bash
cd api && mvn test        # MockMvc web-layer tests + H2 repository tests
cd worker && npm test     # node:test unit tests (tags, srcset, env, config, retry)
```

CI (`.github/workflows/ci.yml`) runs both on push and pull requests.

## Security

- `/ingest` and `/exists` are protected by a `X-KRETEA-AUTH` header check. Requests without the correct secret get a 401.
- GET endpoints are rate-limited per IP (100 req/min by default). The client IP is the last `X-Forwarded-For` entry (the one added by Caddy); without the header the socket address is used. Over the limit the API answers 429 with `Retry-After`.
- CORS is locked to `https://trends.kretea.com` in production, `http://localhost:3000` in local profile, and only allows read-only methods.
- Ingest validates input: http(s) URLs up to 1000 chars, title up to 500, at most 20 style tags (255 chars each) and 20 primary colors as hex codes (`#rgb`, `#rrggbb`, ...).
- Feed and search responses carry `Cache-Control: max-age=60, public`.

## Project structure

```
kretea-trends/
├── api/                  Spring Boot REST API
│   ├── src/main/java/com/kretea/trends/
│   │   ├── controller/   TrendController.java
│   │   ├── model/        Trend.java
│   │   ├── dto/          TrendIngestRequest.java
│   │   ├── repository/   TrendRepository.java
│   │   ├── security/     SecurityFilter.java, RateLimitFilter.java
│   │   ├── config/       WebConfig.java
│   │   └── exception/    GlobalExceptionHandler.java
│   └── src/main/resources/
│       ├── application.yml
│       ├── application-local.yml
│       └── application-prod.yml
├── worker/               Node.js scraper
│   └── src/
│       ├── scrapers/     awwwards.js, dribbble.js, behance.js
│       ├── services/     api.js, intelligence.js
│       ├── lib/          tags.js, srcset.js, env.js (pure logic, tested)
│       └── config/       index.js
├── api-rs/               Rust Lambda API (production)
├── deploy/aws/           CloudFormation for the Lambda + DynamoDB stack
├── deploy/               Self-host stack (Postgres, Java API, Caddy, backups) for one VM
└── docker-compose.yml    Local development stack
```
