#!/usr/bin/env bash
# Bundles the worker for Lambda and deploys the weekly ingest stack (see README.md).
#
#   KRETEA_AUTH_SECRET=... API_URL=... ./deploy/aws/deploy-ingest.sh   # first deploy / rotate
#   ./deploy/aws/deploy-ingest.sh             # update code, keep the stored secret and URL
#   SKIP_BUILD=1 ./deploy/aws/deploy-ingest.sh
# Extra CloudFormation parameters (e.g. ScheduleState=DISABLED) can be passed as arguments.
set -euo pipefail

REGION="${AWS_REGION:-eu-north-1}"
STACK="${INGEST_STACK:-kretea-trends-ingest}"
ARTIFACT_STACK="${ARTIFACT_STACK:-kretea-trends-artifacts}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DIST="$ROOT/worker/dist/lambda"
ACCOUNT="$(aws sts get-caller-identity --query Account --output text)"
CFN_ROLE_ARN="${CFN_ROLE_ARN:-arn:aws:iam::$ACCOUNT:role/kretea-trends-cfn-deploy}"

if [[ -z "${SKIP_BUILD:-}" ]]; then
  (cd "$ROOT/worker" && PUPPETEER_SKIP_DOWNLOAD=1 npm ci --no-audit --no-fund && npm run build:lambda)
  rm -f "$DIST/ingest.zip"
  # Fixed timestamp/permissions: the same build gives the same zip hash (no needless updates).
  (cd "$DIST" && "${PYTHON:-python}" -c "
import zipfile
with zipfile.ZipFile('ingest.zip', 'w', zipfile.ZIP_DEFLATED) as z:
    info = zipfile.ZipInfo('index.mjs', (2000, 1, 1, 0, 0, 0))
    info.external_attr = 0o644 << 16
    z.writestr(info, open('index.mjs', 'rb').read())
")
fi
[[ -f "$DIST/ingest.zip" ]] || { echo "missing $DIST/ingest.zip" >&2; exit 1; }

aws cloudformation deploy --region "$REGION" --stack-name "$ARTIFACT_STACK" \
  --template-file "$ROOT/deploy/aws/artifacts.yaml" --role-arn "$CFN_ROLE_ARN" \
  --no-fail-on-empty-changeset

BUCKET="$(aws cloudformation describe-stacks --region "$REGION" --stack-name "$ARTIFACT_STACK" \
  --query "Stacks[0].Outputs[?OutputKey=='BucketName'].OutputValue" --output text)"
HASH="$(sha256sum "$DIST/ingest.zip" | cut -c1-16)"
KEY="kretea-trends-ingest/$HASH.zip"
(cd "$DIST" && aws s3 cp --region "$REGION" --only-show-errors "ingest.zip" "s3://$BUCKET/$KEY")

PARAMS=("CodeBucket=$BUCKET" "CodeKey=$KEY" "$@")
[[ -n "${KRETEA_AUTH_SECRET:-}" ]] && PARAMS+=("AuthSecret=$KRETEA_AUTH_SECRET")
[[ -n "${API_URL:-}" ]] && PARAMS+=("ApiUrl=$API_URL")
# Parameters left out (e.g. AuthSecret, ApiUrl) keep their current value.
aws cloudformation deploy --region "$REGION" --stack-name "$STACK" \
  --template-file "$ROOT/deploy/aws/ingest.yaml" \
  --capabilities CAPABILITY_IAM --role-arn "$CFN_ROLE_ARN" --no-fail-on-empty-changeset \
  --parameter-overrides "${PARAMS[@]}"

aws cloudformation describe-stacks --region "$REGION" --stack-name "$STACK" \
  --query "Stacks[0].Outputs" --output table
