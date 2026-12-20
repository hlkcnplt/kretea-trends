#!/usr/bin/env bash
# Builds the Rust Lambda and deploys both CloudFormation stacks (see README.md).
#
#   ./deploy/aws/deploy.sh                 # build + deploy, keep the stored secret
#   KRETEA_AUTH_SECRET=... ./deploy/aws/deploy.sh   # first deploy / rotate the secret
#   SKIP_BUILD=1 ./deploy/aws/deploy.sh    # reuse api-rs/target/lambda/.../bootstrap.zip
set -euo pipefail

REGION="${AWS_REGION:-eu-north-1}"
STACK="${STACK:-kretea-trends-api}"
ARTIFACT_STACK="${ARTIFACT_STACK:-kretea-trends-artifacts}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
ZIP="$ROOT/api-rs/target/lambda/kretea-trends-api/bootstrap.zip"
ACCOUNT="$(aws sts get-caller-identity --query Account --output text)"
# Service role from bootstrap-role.sh (CloudFormation cannot forward `aws login` credentials).
CFN_ROLE_ARN="${CFN_ROLE_ARN:-arn:aws:iam::$ACCOUNT:role/kretea-trends-cfn-deploy}"

if [[ -z "${SKIP_BUILD:-}" ]]; then
  (cd "$ROOT/api-rs" && cargo lambda build --release --arm64 --bin kretea-trends-api --output-format zip)
fi
[[ -f "$ZIP" ]] || { echo "missing $ZIP" >&2; exit 1; }

aws cloudformation deploy --region "$REGION" --stack-name "$ARTIFACT_STACK" \
  --template-file "$ROOT/deploy/aws/artifacts.yaml" --role-arn "$CFN_ROLE_ARN" \
  --no-fail-on-empty-changeset

BUCKET="$(aws cloudformation describe-stacks --region "$REGION" --stack-name "$ARTIFACT_STACK" \
  --query "Stacks[0].Outputs[?OutputKey=='BucketName'].OutputValue" --output text)"
HASH="$(sha256sum "$ZIP" | cut -c1-16)"
KEY="kretea-trends-api/$HASH.zip"
# Relative path: works with the Windows AWS CLI from Git Bash too.
(cd "$(dirname "$ZIP")" && aws s3 cp --region "$REGION" --only-show-errors "bootstrap.zip" "s3://$BUCKET/$KEY")

PARAMS=("CodeBucket=$BUCKET" "CodeKey=$KEY")
if [[ -n "${KRETEA_AUTH_SECRET:-}" ]]; then
  PARAMS+=("AuthSecret=$KRETEA_AUTH_SECRET")
fi
# Parameters left out (e.g. AuthSecret) keep their current value.
aws cloudformation deploy --region "$REGION" --stack-name "$STACK" \
  --template-file "$ROOT/deploy/aws/template.yaml" \
  --capabilities CAPABILITY_IAM --role-arn "$CFN_ROLE_ARN" --no-fail-on-empty-changeset \
  --parameter-overrides "${PARAMS[@]}"

aws cloudformation describe-stacks --region "$REGION" --stack-name "$STACK" \
  --query "Stacks[0].Outputs" --output table
