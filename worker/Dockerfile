# syntax=docker/dockerfile:1
#
# Default target (slim): RSS-only worker, no browser, runs as the non-root `node` user.
#   docker build -t kretea-worker ./worker
# Optional target (chrome): adds Debian's Chromium for ENABLE_PUPPETEER_SCRAPERS=true.
#   docker build --target chrome -t kretea-worker:chrome ./worker
# Run with --init (compose: `init: true`) so SIGTERM/SIGINT stop the process promptly.

ARG NODE_VERSION=24

FROM node:${NODE_VERSION}-slim AS deps
WORKDIR /app
# puppeteer stays a regular dependency (the opt-in scrapers import it), but never downloads a browser here.
ENV PUPPETEER_SKIP_DOWNLOAD=true
COPY package.json package-lock.json ./
RUN npm ci --omit=dev --no-audit --no-fund && npm cache clean --force

FROM node:${NODE_VERSION}-slim AS app
ENV NODE_ENV=production \
    PUPPETEER_SKIP_DOWNLOAD=true
WORKDIR /app
# Files stay root-owned (read-only for the app); the worker writes nothing to disk.
COPY --from=deps /app/node_modules ./node_modules
COPY package.json ./
COPY src ./src
USER node
CMD ["node", "src/index.js"]

FROM app AS chrome
USER root
RUN apt-get update \
    && apt-get install -y --no-install-recommends chromium \
       fonts-ipafont-gothic fonts-wqy-zenhei fonts-thai-tlwg fonts-freefont-ttf \
    && rm -rf /var/lib/apt/lists/*
# Still opt-in: set ENABLE_PUPPETEER_SCRAPERS=true at run time.
ENV PUPPETEER_EXECUTABLE_PATH=/usr/bin/chromium
USER node

# Last stage = default target.
FROM app AS slim
