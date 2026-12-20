# AWS serverless deployment (Lambda + DynamoDB)

The Rust API in [`api-rs/`](../../api-rs) runs as one AWS Lambda function behind a Lambda
Function URL, with data in DynamoDB. It is sized to stay inside the AWS **always-free** limits,
so it costs $0 a month at this project's traffic:

| Resource | Setting | Always-free limit |
|---|---|---|
| Lambda | arm64, 128 MB, 10 s timeout, `provided.al2023` | 1M requests + 400k GB-s / month |
| DynamoDB `kretea-trends` | provisioned: table 10 RCU / 15 WCU, GSI `gsi1` 15 RCU / 10 WCU | 25 GB, 25 RCU, 25 WCU |
| CloudWatch Logs | `/aws/lambda/kretea-trends-api`, 7-day retention, INFO, one line per request | 5 GB |
| S3 artifact bucket | one Lambda zip of a few MB, old zips expire after 30 days | (fractions of a cent) |

Provisioned capacity without auto scaling means DynamoDB throttles instead of billing more;
the API answers 503 with `Retry-After` when that happens (the worker retries 5xx). There is
no API Gateway, VPC, NAT, Secrets Manager, X-Ray, PITR or reserved/provisioned concurrency.
The shared secret is a `NoEcho` CloudFormation parameter stored as a Lambda environment
variable (Secrets Manager would cost money).

CORS (`https://trends.kretea.com` and `http://localhost:3000`, GET/HEAD only) is configured on
the Function URL in `template.yaml`, not in code.

## Files

- `template.yaml`: table, GSI, log group, function, least-privilege role, Function URL.
- `artifacts.yaml`: private S3 bucket for the Lambda zip (CloudFormation only accepts code for
  custom runtimes from S3).
- `bootstrap-role.sh`: one-time creation of the IAM role CloudFormation deploys with. Needed
  because credentials from `aws login` cannot be forwarded by CloudFormation to other
  services (every resource fails with "The security token included in the request is
  invalid"). The role can only manage the resources these stacks own.
- `deploy.sh`: builds the arm64 zip, uploads it, deploys both stacks.
- `ingest.yaml` + `deploy-ingest.sh`: the weekly ingest (see below).

## Prerequisites

- Rust (`scoop install rustup`, `rustup default stable`), cargo-lambda (`pip install cargo-lambda`,
  brings zig for cross-compiling). On Windows without MSVC use the GNU toolchain
  (`rustup default stable-x86_64-pc-windows-gnu`, `scoop install mingw`) for `cargo test`.
- AWS CLI logged in to the account (region `eu-north-1`).

## First deploy

```bash
bash deploy/aws/bootstrap-role.sh          # once per account
# Reuse the worker's current secret without printing it:
export KRETEA_AUTH_SECRET="$(ssh -i ~/.ssh/lightsail-eu-north-1.pem ubuntu@51.20.100.191 \
  "sudo grep ^KRETEA_AUTH_SECRET= /opt/kretea-trends/deploy/.env" | cut -d= -f2- | tr -d '\r\"')"
bash deploy/aws/deploy.sh
```

The stack output `FunctionUrl` is the new API base URL (`https://<id>.lambda-url.eu-north-1.on.aws/`).

## Updates

```bash
bash deploy/aws/deploy.sh   # the stored secret is kept when KRETEA_AUTH_SECRET is unset
```

The zip's content hash is part of its S3 key, so CloudFormation updates the function code only
when the build changed.

## Switching traffic (manual)

1. Worker: set `API_URL=<FunctionUrl>v1/trends/ingest` in `worker/.env`.
2. Frontend: set `NEXT_PUBLIC_API_URL` of the Pages project to the Function URL (without the
   trailing slash, if the app expects that) and redeploy.
3. After a few days without problems, stop and delete the Lightsail instance and release
   its static IP.

## Weekly ingest (Lambda + Bedrock)

Stack `kretea-trends-ingest` runs the worker's RSS pipeline once a week without a machine of
its own: EventBridge Scheduler (`cron(0 6 ? * MON *)`, UTC) invokes a Node.js Lambda that reads
the feeds, skips items the API already has, and for at most 60 new items downloads the image,
extracts colours and asks Amazon Bedrock for 3 style tags (`AI_PROVIDER=bedrock`, Converse API,
same prompt as the local LLM), then posts to the ingest endpoint.

| Resource | Setting |
|---|---|
| Lambda `kretea-trends-ingest` | `nodejs24.x`, arm64, 512 MB (peak ~245 MB), 10 min timeout, no async retries |
| Bedrock | inference profile `eu.amazon.nova-lite-v1:0`, paced to 18 requests/min (quota 20) |
| Scheduler `kretea-trends-ingest-weekly` | Monday 06:00 UTC, no retries |
| CloudWatch Logs | `/aws/lambda/kretea-trends-ingest`, 7-day retention |

Cost: Lambda (~2 GB-min per run) and Scheduler stay in the free tier. Bedrock is the only
cost: about 2,100 input (1,500-2,700, by image size) + 15 output tokens per image with Nova Lite,
i.e. roughly 0.55 M tokens a month at 60 items a week, a few US cents. The function role may only call
`bedrock:InvokeModel` on that inference profile (and the model behind it, only through the
profile) and write its own logs; the scheduler role may only invoke the function. The ingest
secret is a `NoEcho` parameter, like in the API stack.

```bash
bash deploy/aws/bootstrap-role.sh   # once, or after this file's policy changed
# First deploy: take URL and secret from worker/.env without printing them
KRETEA_AUTH_SECRET="$(grep '^KRETEA_AUTH_SECRET=' worker/.env | cut -d= -f2- | tr -d '\r"')" \
API_URL="$(grep '^API_URL=' worker/.env | cut -d= -f2- | tr -d '\r"')" \
  bash deploy/aws/deploy-ingest.sh
bash deploy/aws/deploy-ingest.sh    # later code updates keep the stored secret and URL
bash deploy/aws/deploy-ingest.sh ScheduleState=DISABLED   # pause the schedule
```

Run it now and see the summary (counters and Bedrock token usage are also logged):

```bash
aws lambda invoke --region eu-north-1 --function-name kretea-trends-ingest \
  --cli-read-timeout 700 --log-type Tail --query LogResult --output text out.json \
  | base64 -d | tail -3 && cat out.json
```

Switching to Claude Haiku 5.5 (the originally chosen model) is a parameter change, but it
first needs, once, in the Bedrock console: the Anthropic use-case form and
the model's Marketplace agreement. Then:
`bash deploy/aws/deploy-ingest.sh BedrockProfileId=eu.anthropic.claude-haiku-5-5 BedrockFoundationModelId=anthropic.claude-haiku-5-5`.

Notes: Awwwards' `robots.txt` disallows its feed, so it is skipped; Lapa Ninja sometimes
answers 403 to AWS addresses.

## Maintenance

Delete a trend with its search index items (decrements the counter):

```bash
cd api-rs && TABLE_NAME=kretea-trends cargo run --bin admin -- delete "<sourceUrl>"
```

Logs: `aws logs tail /aws/lambda/kretea-trends-api --region eu-north-1 --since 1h` (the ingest:
`/aws/lambda/kretea-trends-ingest`). From Git Bash, prefix with `MSYS_NO_PATHCONV=1`.

The table has deletion protection and `DeletionPolicy: Retain`; deleting the stack keeps
the data.
