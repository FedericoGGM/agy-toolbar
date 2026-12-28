#!/usr/bin/env bash
set -euo pipefail

REPO_URL="${AGY_TOOLBAR_REPO:-https://github.com/FedericoGGM/agy-toolbar.git}"
INSTALL_DIR="${AGY_TOOLBAR_INSTALL_DIR:-$HOME/.local/bin}"
SETTINGS_FILE="${AGY_SETTINGS_FILE:-$HOME/.gemini/antigravity-cli/settings.json}"
BINARY_NAME="agy-toolbar"

ACTION="install"
CONFIGURE_AGY=true
STACK_WITH_DEFAULT=false
KEEP_CONFIG=false
FORCE_CONFIG=false

usage() {
  cat <<EOF
Install or uninstall agy-toolbar (custom Rust status bar for Antigravity CLI).

Usage:
  ./install.sh [options]
  ./install.sh --uninstall [options]

Actions:
  (default)             Build and install agy-toolbar, and configure agy
  --uninstall           Remove agy-toolbar and restore the default agy status line

Install options:
  --install-dir <dir>   Directory to install the binary (default: ~/.local/bin)
  --stack               Set stack_with_default=true (keep built-in status line too)
  --no-config           Install binary only; do not edit settings.json

Uninstall options:
  --install-dir <dir>   Directory where the binary is installed (default: ~/.local/bin)
  --keep-config         Remove binary only; leave settings.json untouched
  --force-config        Remove statusLine from settings.json even if it points elsewhere

General:
  -h, --help            Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --uninstall|uninstall)
      ACTION="uninstall"
      shift
      ;;
    --install-dir)
      [[ $# -ge 2 ]] || { echo "Error: --install-dir requires a value" >&2; exit 1; }
      INSTALL_DIR="$2"
      shift 2
      ;;
    --stack)
      STACK_WITH_DEFAULT=true
      shift
      ;;
    --no-config)
      CONFIGURE_AGY=false
      shift
      ;;
    --keep-config)
      KEEP_CONFIG=true
      shift
      ;;
    --force-config)
      FORCE_CONFIG=true
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

INSTALL_PATH="$INSTALL_DIR/$BINARY_NAME"

configure_settings() {
  local settings_dir
  settings_dir="$(dirname "$SETTINGS_FILE")"
  mkdir -p "$settings_dir"

  if [[ ! -f "$SETTINGS_FILE" ]]; then
    printf '{}\n' > "$SETTINGS_FILE"
  fi

  local stack_json="false"
  if [[ "$STACK_WITH_DEFAULT" == true ]]; then
    stack_json="true"
  fi

  if command -v jq >/dev/null 2>&1; then
    local tmp_settings
    tmp_settings="$(mktemp)"
    jq --arg cmd "$INSTALL_PATH" --argjson stack "$stack_json" \
      '.statusLine = {"type": "command", "command": $cmd, "padding": 0, "enabled": true, "stack_with_default": $stack}' \
      "$SETTINGS_FILE" > "$tmp_settings"
    mv "$tmp_settings" "$SETTINGS_FILE"
    echo "Updated $SETTINGS_FILE"
  elif command -v python3 >/dev/null 2>&1; then
    python3 - "$SETTINGS_FILE" "$INSTALL_PATH" "$stack_json" <<'PY'
import json, sys
path, cmd, stack_str = sys.argv[1], sys.argv[2], sys.argv[3]
with open(path, "r", encoding="utf-8") as f:
    raw = f.read().strip()
data = json.loads(raw) if raw else {}
data["statusLine"] = {
    "type": "command",
    "command": cmd,
    "padding": 0,
    "enabled": True,
    "stack_with_default": stack_str == "true",
}
with open(path, "w", encoding="utf-8") as f:
    json.dump(data, f, indent=2)
    f.write("\n")
PY
    echo "Updated $SETTINGS_FILE"
  else
    echo ""
    echo "Warning: Neither 'jq' nor 'python3' found; skipped auto-editing $SETTINGS_FILE." >&2
    echo "Enable manually inside agy with:" >&2
    echo "  /statusline $INSTALL_PATH" >&2
  fi
}

remove_from_settings() {
  if [[ ! -f "$SETTINGS_FILE" ]]; then
    echo "Settings file not found at $SETTINGS_FILE (nothing to update)."
    return
  fi

  local force_flag="false"
  if [[ "$FORCE_CONFIG" == true ]]; then
    force_flag="true"
  fi

  if command -v jq >/dev/null 2>&1; then
    local current_cmd
    current_cmd="$(jq -r '.statusLine.command // ""' "$SETTINGS_FILE")"
    if [[ -z "$current_cmd" ]]; then
      echo "No statusLine configured in $SETTINGS_FILE."
      return
    fi
    if [[ "$force_flag" != "true" && "$current_cmd" != *"$BINARY_NAME"* ]]; then
      echo "Skipping $SETTINGS_FILE: statusLine points to '$current_cmd' (use --force-config to remove anyway)."
      return
    fi
    local tmp_settings
    tmp_settings="$(mktemp)"
    jq 'del(.statusLine)' "$SETTINGS_FILE" > "$tmp_settings"
    mv "$tmp_settings" "$SETTINGS_FILE"
    echo "Removed statusLine configuration from $SETTINGS_FILE"
  elif command -v python3 >/dev/null 2>&1; then
    python3 - "$SETTINGS_FILE" "$BINARY_NAME" "$force_flag" <<'PY'
import json, sys
path, binary_name, force_str = sys.argv[1], sys.argv[2], sys.argv[3]
with open(path, "r", encoding="utf-8") as f:
    raw = f.read().strip()
data = json.loads(raw) if raw else {}
sl = data.get("statusLine")
if not isinstance(sl, dict):
    print(f"No statusLine configured in {path}.")
    sys.exit(0)
cmd = str(sl.get("command", ""))
if force_str != "true" and binary_name not in cmd:
    print(f"Skipping {path}: statusLine points to '{cmd}' (use --force-config to remove anyway).")
    sys.exit(0)
del data["statusLine"]
with open(path, "w", encoding="utf-8") as f:
    json.dump(data, f, indent=2)
    f.write("\n")
print(f"Removed statusLine configuration from {path}")
PY
  else
    echo "Warning: Neither 'jq' nor 'python3' found; remove 'statusLine' from $SETTINGS_FILE manually or run '/statusline delete' in agy." >&2
  fi
}

do_install() {
  if ! command -v cargo >/dev/null 2>&1; then
    if [[ -x "$HOME/.cargo/bin/cargo" ]]; then
      export PATH="$HOME/.cargo/bin:$PATH"
    else
      echo "Error: Rust/Cargo is required to build agy-toolbar." >&2
      echo "Install Rust from https://rustup.rs/ and re-run this script:" >&2
      echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh" >&2
      exit 1
    fi
  fi

  TMP_DIR=""
  cleanup() {
    if [[ -n "$TMP_DIR" && -d "$TMP_DIR" ]]; then
      rm -rf "$TMP_DIR"
    fi
  }
  trap cleanup EXIT

  local script_dir=""
  if [[ -n "${BASH_SOURCE[0]:-}" && -f "${BASH_SOURCE[0]}" ]]; then
    script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  fi

  local src_dir
  if [[ -n "$script_dir" && -f "$script_dir/Cargo.toml" ]] && grep -q 'name = "agy-toolbar"' "$script_dir/Cargo.toml"; then
    src_dir="$script_dir"
    echo "Building agy-toolbar from local repository: $src_dir"
  else
    command -v git >/dev/null 2>&1 || { echo "Error: git is required when running remotely." >&2; exit 1; }
    TMP_DIR="$(mktemp -d)"
    echo "Cloning $REPO_URL..."
    git clone --depth 1 "$REPO_URL" "$TMP_DIR/agy-toolbar"
    src_dir="$TMP_DIR/agy-toolbar"
  fi

  (cd "$src_dir" && cargo build --release)

  mkdir -p "$INSTALL_DIR"
  install -m 755 "$src_dir/target/release/$BINARY_NAME" "$INSTALL_PATH"
  echo "Installed binary to: $INSTALL_PATH"

  if [[ "$CONFIGURE_AGY" == true ]]; then
    configure_settings
  else
    echo "Skipped updating $SETTINGS_FILE (--no-config)."
    echo "Enable inside agy with: /statusline $INSTALL_PATH"
  fi

  echo ""
  echo "Done! Start or resume an agy session to see agy-toolbar."
  echo "To uninstall later, run:"
  echo "  curl -fsSL https://raw.githubusercontent.com/FedericoGGM/agy-toolbar/main/install.sh | bash -s -- --uninstall"
}

do_uninstall() {
  if [[ -f "$INSTALL_PATH" ]]; then
    rm -f "$INSTALL_PATH"
    echo "Removed binary: $INSTALL_PATH"
  else
    echo "Binary not found at $INSTALL_PATH (already removed)."
  fi

  if [[ "$KEEP_CONFIG" == true ]]; then
    echo "Kept $SETTINGS_FILE untouched (--keep-config)."
  else
    remove_from_settings
  fi

  echo ""
  echo "Uninstall complete. Antigravity CLI will use its built-in status line."
}

if [[ "$ACTION" == "uninstall" ]]; then
  do_uninstall
else
  do_install
fi
