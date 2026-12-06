# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Shared by the scripts in this folder, which read it with `.`.

fail() { # message: for the run's log and its summary page, then stop
  echo "::error::$1" >&2
  exit 1
}

# The workspace version in ./Cargo.toml.
workspace_version() {
  awk '
    { sub(/\r$/, "") }
    /^\[/ { inside = ($0 == "[workspace.package]") }
    inside && /^version[ \t]*=/ { gsub(/[^0-9A-Za-z.+-]/, "", $3); print $3; exit }
  ' Cargo.toml
}

# Where one build's files go, in the builds bucket and in the release bucket:
#   <kind>/<version>-<build>-<first twelve of the commit>
# ISONOMIC_BUILD_KIND is nightly (the main branch), tags or branches.
build_key() {
  local kind=${ISONOMIC_BUILD_KIND:-branches} version build
  case $kind in
    nightly | tags | branches) ;;
    *) fail "ISONOMIC_BUILD_KIND is \"$kind\": it is nightly, tags or branches" ;;
  esac
  version=$(workspace_version)
  [ -n "$version" ] || fail "Cargo.toml names no workspace version"
  build=${ISONOMIC_BUILD_NUMBER:-$(git rev-list --count HEAD)}
  echo "$kind/$version-$build-$(git rev-parse --short=12 HEAD)"
}

# Sign in to the storage account, for the `aws` commands that follow.
#
# - With ISONOMIC_AWS_ROLE (a role's ARN), the run's own identity token is
#   exchanged for an hour's keys of that role. The job needs the permission
#   `id-token: write`, and the role must trust this repository's runs.
# - Without it, the machine's own sign-in is used.
# - ISONOMIC_AWS_REGION names the region, when the machine has no default.
#
# No token is ever a command's argument: the machines are shared, and a
# command line can be read by every account on them.
store_login() {
  command -v aws > /dev/null || fail "this machine has no aws command, which the bucket uploads need: install the AWS command line tools on it"
  if [ -n "${ISONOMIC_AWS_REGION:-}" ]; then
    export AWS_REGION=$ISONOMIC_AWS_REGION AWS_DEFAULT_REGION=$ISONOMIC_AWS_REGION
  fi
  if [ -n "${ISONOMIC_AWS_ROLE:-}" ]; then
    if [ -z "${ACTIONS_ID_TOKEN_REQUEST_URL:-}" ] || [ -z "${ACTIONS_ID_TOKEN_REQUEST_TOKEN:-}" ]; then
      fail "ISONOMIC_AWS_ROLE is set and this run cannot ask for an identity token: give the job the permission id-token: write"
    fi
    local token keys
    token=$(umask 077 && mktemp "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/isonomic-identity.XXXXXX")
    if ! curl -sS --fail --config - << CONFIG | sed -n 's/.*"value" *: *"\([^"]*\)".*/\1/p' | tr -d '\n' > "$token"; then
url = "$ACTIONS_ID_TOKEN_REQUEST_URL&audience=sts.amazonaws.com"
header = "Authorization: bearer $ACTIONS_ID_TOKEN_REQUEST_TOKEN"
CONFIG
      rm -f "$token"
      fail "the run's identity token could not be fetched"
    fi
    if [ ! -s "$token" ]; then
      rm -f "$token"
      fail "the run's identity token could not be read"
    fi
    # The token goes in as a file. On Windows the program wants the
    # path spelled with a drive.
    local path=$token
    if command -v cygpath > /dev/null; then path=$(cygpath -m "$token"); fi
    keys=$(aws sts assume-role-with-web-identity --role-arn "$ISONOMIC_AWS_ROLE" \
      --role-session-name isonomic-release --web-identity-token "file://$path" \
      --query 'Credentials.[AccessKeyId,SecretAccessKey,SessionToken]' --output text) || keys=""
    rm -f "$token"
    [ -n "$keys" ] || fail "the role in ISONOMIC_AWS_ROLE could not be taken with this run's identity"
    local id secret session
    read -r id secret session <<< "$keys"
    export AWS_ACCESS_KEY_ID=$id AWS_SECRET_ACCESS_KEY=$secret AWS_SESSION_TOKEN=$session
  fi
  aws sts get-caller-identity > /dev/null \
    || fail "this machine cannot sign in to the storage account: set ISONOMIC_AWS_ROLE, or sign the machine in"
}
