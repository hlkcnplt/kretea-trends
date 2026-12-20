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

## Maintenance

Delete a trend with its search index items (decrements the counter):

```bash
cd api-rs && TABLE_NAME=kretea-trends cargo run --bin admin -- delete "<sourceUrl>"
```

Logs: `aws logs tail /aws/lambda/kretea-trends-api --region eu-north-1 --since 1h`.

The table has deletion protection and `DeletionPolicy: Retain`; deleting the stack keeps
the data.
