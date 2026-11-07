#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
GIT_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
cd "$GIT_ROOT"

mapfile -t changed < <(
  git diff --name-only HEAD
  git ls-files --others --exclude-standard
)

if ((${#changed[@]} == 0)); then
  exit 0
fi

declare -A lib_filters=()
declare -A test_filters=()
run_all=0
core="mojave/crates/mojave-core"

for path in "${changed[@]}"; do
  [[ -z "$path" ]] && continue
  case "$path" in
    "$core"/src/lib.rs)
      run_all=1
      ;;
    "$core"/src/*/*)
      rest="${path#"$core/src/"}"
      lib_filters["${rest%%/*}"]=1
      ;;
    "$core"/src/*.rs)
      lib_filters["$(basename "$path" .rs)"]=1
      ;;
    "$core"/tests/guests | "$core"/tests/guests/*)
      test_filters[guests]=1
      ;;
    "$core"/tests/*/main.rs)
      rest="${path#"$core/tests/"}"
      test_filters["${rest%%/*}"]=1
      ;;
    "$core"/tests/*.rs)
      test_filters["$(basename "$path" .rs)"]=1
      ;;
    mojave/* | Makefile)
      run_all=1
      ;;
  esac
done

if ((run_all)); then
  exec "$SCRIPT_DIR/test-all.sh"
fi

if ((${#lib_filters[@]} == 0 && ${#test_filters[@]} == 0)); then
  exit 0
fi

cd "$ROOT_DIR"
workspace=0
if grep -q '^\[workspace\]' Cargo.toml; then
  workspace=1
fi

if ((${#lib_filters[@]})); then
  mapfile -t names < <(printf '%s\n' "${!lib_filters[@]}" | sort)
  for name in "${names[@]}"; do
    if ((workspace)); then
      cargo test --workspace --lib "${name}::"
    else
      cargo test --lib "${name}::"
    fi
  done
fi

if ((${#test_filters[@]})); then
  mapfile -t names < <(printf '%s\n' "${!test_filters[@]}" | sort)
  for name in "${names[@]}"; do
    if ((workspace)); then
      cargo test --workspace --test "$name" --features test-support
    else
      cargo test --test "$name" --features test-support
    fi
  done
fi
