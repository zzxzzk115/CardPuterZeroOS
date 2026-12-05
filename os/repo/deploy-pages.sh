#!/bin/bash
# Pages keeps deployments by commit ID. Renewed signatures and reruns of
# one source commit still need a new deployment version.
set -euo pipefail

api="repos/${GITHUB_REPOSITORY:?}"
artifact=$(gh api "$api/actions/runs/${GITHUB_RUN_ID:?}/artifacts" --paginate \
    --jq '.artifacts[] | select(.name == "github-pages" and (.expired | not)) | .id')
[[ $artifact =~ ^[0-9]+$ ]] || { echo "Expected one Pages artifact" >&2; exit 1; }

oidc=$(curl -fsSL --max-time 20 -H "Authorization: bearer ${ACTIONS_ID_TOKEN_REQUEST_TOKEN:?}" \
    "${ACTIONS_ID_TOKEN_REQUEST_URL:?}" | jq -er .value)
printf '::add-mask::%s\n' "$oidc"

tree=$(gh api "$api/git/commits/${GITHUB_SHA:?}" --jq .tree.sha)
version=$(gh api -X POST "$api/git/commits" --jq .sha \
    -f "message=Pages, run $GITHUB_RUN_ID.${GITHUB_RUN_ATTEMPT:?}" \
    -f "tree=$tree" -f "parents[]=$GITHUB_SHA")
deployment=$(gh api -X POST "$api/pages/deployments" -F "artifact_id=$artifact" \
    -f "pages_build_version=$version" -f "oidc_token=$oidc")
unset oidc
id=$(jq -r '.id // (.status_url // "" | split("/") | last) // empty' <<< "$deployment")
url=$(jq -r '.page_url // empty' <<< "$deployment")
id=${id:-$version}

last_status=
for _ in $(seq 120); do
    status=$(gh api "$api/pages/deployments/$id" --jq .status)
    case $status in
        succeed)
            printf 'page_url=%s\n' "$url" >> "${GITHUB_OUTPUT:?}"
            exit 0
            ;;
        deployment_failed|deployment_perms_error|deployment_content_failed|deployment_cancelled|deployment_lost)
            printf 'Pages deployment failed with status %s\n' "$status" >&2
            exit 1
            ;;
    esac
    if [[ -n $status && $status != "$last_status" ]]; then
        printf 'Pages deployment status: %s\n' "$status"
        last_status=$status
    fi
    sleep 5
done
echo "Pages deployment timed out" >&2
exit 1
