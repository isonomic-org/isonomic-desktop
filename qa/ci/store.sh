#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Copy one QA output folder to the private results bucket.
#
#   store.sh <folder> <key prefix under runs/desktop/>
#
# Credentials, in order: the role in ISONOMIC_QA_STORE_ROLE, assumed with this job's
# own identity token (no stored keys); otherwise whatever the machine already
# has, such as a CI machine's instance role. With neither it warns and exits
# 0, so storage never fails a run. The bucket deletes runs/ after 90 days.
set -euo pipefail
dir=$1
prefix=runs/desktop/$2
bucket=${ISONOMIC_QA_STORE_BUCKET:-isonomic-ui-parity}
export AWS_REGION=${ISONOMIC_QA_STORE_REGION:-us-east-1}
export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:/c/Program Files/Amazon/AWSCLIV2"

if [ ! -d "$dir" ]; then
  echo "::warning::$dir does not exist: an earlier step failed before any results were written"
  exit 0
fi
if ! command -v aws >/dev/null; then
  echo "::warning::no storage command line on this machine; results were not stored"
  exit 0
fi
if [ -n "${ISONOMIC_QA_STORE_ROLE:-}" ] && [ -n "${ACTIONS_ID_TOKEN_REQUEST_URL:-}" ]; then
  token_file=$(mktemp)
  curl -fsS -H "Authorization: bearer $ACTIONS_ID_TOKEN_REQUEST_TOKEN" \
    "$ACTIONS_ID_TOKEN_REQUEST_URL&audience=sts.amazonaws.com" \
    | "${ISONOMIC_QA_PYTHON:-python3}" -I -c 'import json,sys; print(json.load(sys.stdin)["value"])' > "$token_file"
  export AWS_ROLE_ARN=$ISONOMIC_QA_STORE_ROLE AWS_WEB_IDENTITY_TOKEN_FILE=$token_file
  export AWS_ROLE_SESSION_NAME="desktop-qa-${GITHUB_RUN_ID:-local}"
fi
if ! err=$(aws sts get-caller-identity 2>&1 >/dev/null); then
  echo "::warning::no credentials for the results bucket; results were not stored: $(echo "$err" | tail -n 1)"
  exit 0
fi
aws s3 cp --recursive --only-show-errors "$dir" "s3://$bucket/$prefix/"
echo "stored s3://$bucket/$prefix/"
