#!/usr/bin/env bash
set -euo pipefail

: "${CARGO_REGISTRY_TOKEN:?Trusted Publishing did not return a token}"
version="${GITHUB_REF_NAME#v}"
crates=(
  qrcode-core qrcode-render qrcode-image qrcode-parse qrcode-decode
  qrcode-svg qrcode-eps qrcode-pic qrcode-html qrcode-pdf qrcode-rs
)
# Enable after the first manual publication and Trusted Publishing setup.
if [[ ${PUBLISH_QRINK:-false} == true ]]; then
  crates+=(qrink)
fi
log=$(mktemp)
trap 'rm -f "$log"' EXIT

# Query the registry outside the checkout so the workspace cannot satisfy the lookup.
visible() (
  cd "$RUNNER_TEMP"
  cargo info "$1@$version" --registry crates-io >/dev/null 2>&1
)

for crate in "${crates[@]}"; do
  if visible "$crate"; then
    echo "$crate $version is already indexed"
    continue
  fi

  # Allow five minutes for the last publish before the 30-minute token expires.
  if (( SECONDS >= 1500 )); then
    echo "retry=true" >> "$GITHUB_OUTPUT"
    exit 0
  fi

  if ! cargo publish --locked --registry crates-io --package "$crate" 2>&1 | tee "$log"; then
    if ! visible "$crate"; then
      if grep -Eqi 'Too Many Requests|status( code)?:? 429|HTTP[^ ]* 429' "$log"; then
        echo "Rate limited on $crate. The next pass will wait before reauthentication."
        echo "PUBLISH_RATE_LIMITED=true" >> "$GITHUB_ENV"
        echo "retry=true" >> "$GITHUB_OUTPUT"
        exit 0
      fi
      exit 1
    fi
  fi

  for attempt in {1..30}; do
    if visible "$crate"; then
      break
    fi
    if (( attempt == 30 )); then
      echo "$crate $version did not reach the crates.io index in time" >&2
      exit 1
    fi
    sleep 10
  done
  if [[ "$crate" != "${crates[${#crates[@]}-1]}" ]]; then
    sleep "$PUBLISH_COOLDOWN_SECONDS"
  fi
done
