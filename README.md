# kretea-trends

A headless data engine that scrapes, analyzes, and serves design trends. Powers the trends feed at `https://trends.kretea.com`.

## How it works

Three services work together:

| Service | Stack | Role |
|---|---|---|
| `api-rs` | Rust on AWS Lambda (arm64) | Production API: ingests, stores and serves trend data via REST |
| DynamoDB | AWS, provisioned within the always-free tier | Production storage |
| `worker` | Node.js 24 | Reads design-gallery RSS feeds on a 24h schedule (legacy Puppeteer scrapers opt-in) |
| `api` + Postgres | Java 17, Spring Boot 3, PostgreSQL 17 | The original API; kept for local development and self-hosting with `deploy/` |

The worker reads the official RSS feeds of design galleries, runs each image through a local LLM (via an OpenAI-compatible endpoint like LM Studio or Ollama) to extract style tags and dominant colors, then POSTs results to the API.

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
CloudFormation in [`deploy/aws/`](deploy/aws/README.md). The worker runs there too: once a week a
Lambda function runs the RSS pipeline and tags images with Amazon Bedrock (a few cents a month);
locally it can still run against a local LLM.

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

### Worker image

[`worker/Dockerfile`](worker/Dockerfile) builds a slim Node 24 image by default: production dependencies only
(`npm ci --omit=dev`), no browser (`PUPPETEER_SKIP_DOWNLOAD`), running as the non-root `node` user. A dry run
needs no secrets:

```bash
docker build -t kretea-worker ./worker
docker run --rm --init -e DRY_RUN=true -e RUN_ONCE=true -e RSS_MAX_ITEMS_PER_SOURCE=1 kretea-worker
```

The legacy Puppeteer scrapers need a browser. Build the `chrome` target (adds Debian's Chromium and CJK/Thai
fonts) and enable them explicitly; with Compose, set `WORKER_TARGET=chrome` and `ENABLE_PUPPETEER_SCRAPERS=true`.
Enabling them without a browser stops the worker at startup with a message saying so.

```bash
docker build --target chrome -t kretea-worker:chrome ./worker
docker run --rm --init -e ENABLE_PUPPETEER_SCRAPERS=true --env-file worker/.env kretea-worker:chrome
```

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
| `AI_PROVIDER` | `openai-compatible` (local LLM above) or `bedrock` (Amazon Bedrock Converse API) | `openai-compatible` |
| `BEDROCK_MODEL_ID` | Bedrock model or inference profile id, required for `bedrock` | — |
| `BEDROCK_REGION` | Bedrock region (falls back to `AWS_REGION`) | `eu-north-1` |
| `BEDROCK_MAX_RPM` | Client-side pacing of Bedrock calls per minute; `0` = unpaced | `18` |
| `MAX_NEW_ITEMS_PER_RUN` | Max. new items analysed per run; `0` = no limit | `0` |
| `DRY_RUN` | `true` to skip API calls (API_URL/secret then optional) | `false` |

| `RUN_ONCE` | `true` to exit after one run instead of looping | `false` |
| `RSS_SOURCES` | Comma-separated feed names (see below); empty = all | all |
| `RSS_MAX_ITEMS_PER_SOURCE` | Newest items taken per feed and run | `15` |
| `ENABLE_PUPPETEER_SCRAPERS` | `true` to also run the Chromium scrapers in `src/scrapers` (Docker: needs the `chrome` target) | `false` |

`API_URL` and `KRETEA_AUTH_SECRET` are required unless `DRY_RUN=true`; the worker exits with a clear message otherwise.

### Sources

By default the worker only reads official RSS feeds ([`src/sources/rss.js`](worker/src/sources/rss.js)), so a run
needs no Chromium. Feeds are fetched with a generic `kretea-trends-worker` User-Agent, a 15s timeout, at most 3 at
a time, and with conditional GET (ETag / If-Modified-Since). Before each feed the host's `robots.txt` is checked and
a disallowed feed is skipped.

| Name | Feed | Notes |
|---|---|---|
| `behance` | behance.net/feeds/projects | Non-Latin titles arrive as `?`; those fall back to "Behance Project" |
| `siteinspire` | siteinspire.com/websites/feed | |
| `minimalgallery` | minimal.gallery/feed/ | |
| `lapaninja` | lapa.ninja/rss.xml | |
| `abduzeedo` | abduzeedo.com/rss.xml | Feed sometimes returns an error document (0 items) |
| `awwwards` | awwwards.com/feed/ | Skipped at runtime: Awwwards' `robots.txt` disallows `/feed` |

The Puppeteer scrapers for Awwwards, Dribbble and Behance are blocked by the sites' bot protection, so they are off
by default. Do not try to work around that.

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
cd worker && npm test     # node:test unit tests (tags, srcset, env, config, retry, RSS adapters with fixture XML)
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
│       ├── sources/      rss.js (feed adapters, default)
│       ├── scrapers/     awwwards.js, dribbble.js, behance.js (Puppeteer, opt-in)
│       ├── services/     api.js, intelligence.js
│       ├── lib/          feed.js, robots.js, http.js, tags.js, srcset.js, env.js (pure logic, tested)
│       └── config/       index.js
├── api-rs/               Rust Lambda API (production)
├── deploy/aws/           CloudFormation for the Lambda + DynamoDB stack
├── deploy/               Self-host stack (Postgres, Java API, Caddy, backups) for one VM
└── docker-compose.yml    Local development stack
```
