#!/usr/bin/env bash
# Preset isolation. Preset ids, family members, and catalog chips are listed
# below. Adding one of them updates this script in the same change.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$ROOT_DIR"

is_preset() {
  case "$1" in
    z80 | m6502 | m6507 | trs80m1l1 | trs80m1l2 | trs80m3 | zx80 | zx81 | zxspectrum | c64 | nes | sms | msx1)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

is_family() {
  case "$1" in
    trs80m1 | sinclair)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

is_core() {
  case "$1" in
    z80 | m6502 | m6507)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

family_of() {
  case "$1" in
    trs80m1l1 | trs80m1l2)
      printf '%s\n' trs80m1
      ;;
    zx80 | zx81 | zxspectrum)
      printf '%s\n' sinclair
      ;;
  esac
}

is_member() {
  case "$1:$2" in
    trs80m1:trs80m1l1 | trs80m1:trs80m1l2 | sinclair:zx80 | sinclair:zx81 | sinclair:zxspectrum)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

is_restricted() {
  is_preset "$1" || is_family "$1"
}

token_allowed() {
  local kind="$1"
  local owner="$2"
  local token="$3"
  local fam

  if [[ "$token" == "$owner" ]]; then
    return 0
  fi
  if is_core "$token"; then
    return 0
  fi
  if [[ "$kind" == "preset" ]]; then
    fam="$(family_of "$owner")"
    if [[ -n "$fam" && "$token" == "$fam" ]]; then
      return 0
    fi
  elif [[ "$kind" == "family" ]] && is_member "$owner" "$token"; then
    return 0
  fi
  return 1
}

declare -a OWNERS_KIND=()
declare -a OWNERS_ID=()

add_owner() {
  local kind="$1"
  local id="$2"
  local i
  if ((${#OWNERS_ID[@]})); then
    for i in "${!OWNERS_ID[@]}"; do
      if [[ "${OWNERS_KIND[$i]}" == "$kind" && "${OWNERS_ID[$i]}" == "$id" ]]; then
        return
      fi
    done
  fi
  OWNERS_KIND+=("$kind")
  OWNERS_ID+=("$id")
}

is_frontend_segment() {
  case "$1" in
    frontend | frontends | mojave-sdl | mojave-qt | mojave-cli)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

classify() {
  local path="$1"
  local -a parts=()
  local i seg next in_frontend=0 found_tree=0
  OWNERS_KIND=()
  OWNERS_ID=()

  IFS=/ read -r -a parts <<< "$path"
  for i in "${!parts[@]}"; do
    seg="${parts[$i]}"
    next="${parts[$((i + 1))]:-}"
    if [[ "$seg" == "machines" || "$seg" == "devices" ]]; then
      if is_preset "$next"; then
        add_owner preset "$next"
        found_tree=1
      elif [[ "$seg" == "devices" ]] && is_family "$next"; then
        add_owner family "$next"
        found_tree=1
      fi
    elif is_family "$seg"; then
      add_owner family "$seg"
      found_tree=1
    fi
    if is_frontend_segment "$seg"; then
      in_frontend=1
    fi
  done

  if ((found_tree)); then
    return
  fi
  if ((in_frontend)); then
    for seg in "${parts[@]}"; do
      if is_preset "$seg"; then
        add_owner preset "$seg"
      fi
    done
    while IFS= read -r seg; do
      if is_preset "$seg"; then
        add_owner preset "$seg"
      fi
    done < <(basename "$path" .rs | grep -oE '[A-Za-z_][A-Za-z0-9_]*' || true)
  fi
}

violations=0

consider() {
  local path="$1"
  local token i
  declare -A seen=()

  [[ "$path" == *.rs ]] || return 0
  classify "$path"
  if ((${#OWNERS_ID[@]} == 0)); then
    return 0
  fi

  while IFS= read -r token; do
    [[ -n "$token" ]] || continue
    [[ -n "${seen[$token]:-}" ]] && continue
    seen[$token]=1
    is_restricted "$token" || continue
    for i in "${!OWNERS_ID[@]}"; do
      if ! token_allowed "${OWNERS_KIND[$i]}" "${OWNERS_ID[$i]}" "$token"; then
        echo "ISOLATION VIOLATION: $path names $token" >&2
        violations=1
        break
      fi
    done
  done < <(grep -oE '[A-Za-z_][A-Za-z0-9_]*' "$path" || true)
}

scan_dir() {
  local root="$1"
  local mode="$2"
  local file
  if [[ "$mode" == "repo" ]]; then
    while IFS= read -r -d '' file; do
      consider "$file"
    done < <(find "$root" \
      \( -path '*/target' -o -path '*/.git' -o -path '*/coverage' -o -path '*/tests/isolation' \) -prune \
      -o -name '*.rs' -print0)
  else
    while IFS= read -r -d '' file; do
      consider "$file"
    done < <(find "$root" \
      \( -path '*/target' -o -path '*/.git' -o -path '*/coverage' \) -prune \
      -o -name '*.rs' -print0)
  fi
}

if (($# == 0)); then
  scan_dir "$REPO_ROOT" repo
else
  for root in "$@"; do
    if [[ -f "$root" ]]; then
      consider "$root"
    elif [[ -d "$root" ]]; then
      scan_dir "$root" pointed
    else
      echo "isolation guard: $root is not a file or directory" >&2
      exit 1
    fi
  done
fi

exit "$violations"
