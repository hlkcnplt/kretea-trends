#!/usr/bin/env bash
# One-time: creates the IAM role CloudFormation uses to deploy the kretea-trends stacks.
#
# Why: credentials from `aws login` cannot be forwarded by CloudFormation to other
# services (every resource fails with "The security token included in the request is
# invalid"). With a service role CloudFormation acts with the role's own credentials.
# The role can only touch the resources these stacks own. Idempotent; IAM is free.
set -euo pipefail

REGION="${AWS_REGION:-eu-north-1}"
ROLE="${CFN_ROLE_NAME:-kretea-trends-cfn-deploy}"
ACCOUNT="$(aws sts get-caller-identity --query Account --output text)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
cd "$TMP"  # relative file:// paths also work with the Windows AWS CLI

cat > trust.json <<'EOF'
{
  "Version": "2012-10-17",
  "Statement": [{
    "Effect": "Allow",
    "Principal": { "Service": "cloudformation.amazonaws.com" },
    "Action": "sts:AssumeRole"
  }]
}
EOF

cat > policy.json <<EOF
{
  "Version": "2012-10-17",
  "Statement": [
    {
      "Sid": "DynamoDB",
      "Effect": "Allow",
      "Action": "dynamodb:*",
      "Resource": [
        "arn:aws:dynamodb:$REGION:$ACCOUNT:table/kretea-trends",
        "arn:aws:dynamodb:$REGION:$ACCOUNT:table/kretea-trends/*"
      ]
    },
    {
      "Sid": "Lambda",
      "Effect": "Allow",
      "Action": "lambda:*",
      "Resource": [
        "arn:aws:lambda:$REGION:$ACCOUNT:function:kretea-trends-api*",
        "arn:aws:lambda:$REGION:$ACCOUNT:function:kretea-trends-ingest*"
      ]
    },
    {
      "Sid": "Logs",
      "Effect": "Allow",
      "Action": "logs:*",
      "Resource": [
        "arn:aws:logs:$REGION:$ACCOUNT:log-group:/aws/lambda/kretea-trends-api*",
        "arn:aws:logs:$REGION:$ACCOUNT:log-group:/aws/lambda/kretea-trends-ingest*"
      ]
    },
    {
      "Sid": "LogsDescribe",
      "Effect": "Allow",
      "Action": "logs:DescribeLogGroups",
      "Resource": "*"
    },
    {
      "Sid": "FunctionRole",
      "Effect": "Allow",
      "Action": [
        "iam:CreateRole", "iam:DeleteRole", "iam:GetRole", "iam:UpdateAssumeRolePolicy",
        "iam:PutRolePolicy", "iam:GetRolePolicy", "iam:DeleteRolePolicy",
        "iam:ListRolePolicies", "iam:ListAttachedRolePolicies",
        "iam:TagRole", "iam:UntagRole", "iam:PassRole"
      ],
      "Resource": [
        "arn:aws:iam::$ACCOUNT:role/kretea-trends-api-*",
        "arn:aws:iam::$ACCOUNT:role/kretea-trends-ingest-*"
      ]
    },
    {
      "Sid": "Schedule",
      "Effect": "Allow",
      "Action": [
        "scheduler:CreateSchedule", "scheduler:GetSchedule", "scheduler:UpdateSchedule",
        "scheduler:DeleteSchedule", "scheduler:TagResource", "scheduler:UntagResource",
        "scheduler:ListTagsForResource"
      ],
      "Resource": "arn:aws:scheduler:$REGION:$ACCOUNT:schedule/default/kretea-trends-ingest*"
    },
    {
      "Sid": "Artifacts",
      "Effect": "Allow",
      "Action": "s3:*",
      "Resource": [
        "arn:aws:s3:::kretea-trends-artifacts-$ACCOUNT-$REGION",
        "arn:aws:s3:::kretea-trends-artifacts-$ACCOUNT-$REGION/*"
      ]
    }
  ]
}
EOF

if aws iam get-role --role-name "$ROLE" >/dev/null 2>&1; then
  aws iam update-assume-role-policy --role-name "$ROLE" --policy-document "file://trust.json"
else
  aws iam create-role --role-name "$ROLE" --assume-role-policy-document "file://trust.json" \
    --description "CloudFormation service role for the kretea-trends stacks" >/dev/null
fi
aws iam put-role-policy --role-name "$ROLE" --policy-name deploy-kretea-trends \
  --policy-document "file://policy.json"
echo "arn:aws:iam::$ACCOUNT:role/$ROLE"
