#!/usr/bin/env bash
set -euo pipefail

REPO_URL="${AGY_TOOLBAR_REPO:-https://github.com/FedericoGGM/agy-toolbar.git}"
INSTALL_DIR="${AGY_TOOLBAR_INSTALL_DIR:-$HOME/.local/bin}"
SETTINGS_FILE="${AGY_SETTINGS_FILE:-$HOME/.gemini/antigravity-cli/settings.json}"
BINARY_NAME="agy-toolbar"

CONFIGURE_AGY=true
STACK_WITH_DEFAULT=false

usage() {
  cat <<EOF
Install agy-toolbar (custom Rust status bar for Antigravity CLI).

Usage:
  ./install.sh [options]

Options:
  --install-dir <dir>   Directory to install the binary (default: ~/.local/bin)
  --stack               Set stack_with_default=true (keep built-in status line too)
  --no-config           Install binary only; do not edit settings.json
  -h, --help            Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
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

# Locate Cargo (also check default rustup path if not yet on PATH)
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

# Determine source directory: use local checkout if available, otherwise clone into a temp dir
TMP_DIR=""
cleanup() {
  if [[ -n "$TMP_DIR" && -d "$TMP_DIR" ]]; then
    rm -rf "$TMP_DIR"
  fi
}
trap cleanup EXIT

SCRIPT_DIR=""
if [[ -n "${BASH_SOURCE[0]:-}" && -f "${BASH_SOURCE[0]}" ]]; then
  SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
fi

if [[ -n "$SCRIPT_DIR" && -f "$SCRIPT_DIR/Cargo.toml" ]] && grep -q 'name = "agy-toolbar"' "$SCRIPT_DIR/Cargo.toml"; then
  SRC_DIR="$SCRIPT_DIR"
  echo "Building agy-toolbar from local repository: $SRC_DIR"
else
  command -v git >/dev/null 2>&1 || { echo "Error: git is required when running remotely." >&2; exit 1; }
  TMP_DIR="$(mktemp -d)"
  echo "Cloning $REPO_URL..."
  git clone --depth 1 "$REPO_URL" "$TMP_DIR/agy-toolbar"
  SRC_DIR="$TMP_DIR/agy-toolbar"
fi

# Build release binary
(cd "$SRC_DIR" && cargo build --release)

# Install binary
mkdir -p "$INSTALL_DIR"
INSTALL_PATH="$INSTALL_DIR/$BINARY_NAME"
install -m 755 "$SRC_DIR/target/release/$BINARY_NAME" "$INSTALL_PATH"
echo "Installed binary to: $INSTALL_PATH"

# Configure Antigravity CLI settings.json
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

if [[ "$CONFIGURE_AGY" == true ]]; then
  configure_settings
else
  echo "Skipped updating $SETTINGS_FILE (--no-config)."
  echo "Enable inside agy with: /statusline $INSTALL_PATH"
fi

echo ""
echo "Done! Start or resume an agy session to see agy-toolbar."
echo "To uninstall later, run:"
echo "  curl -fsSL https://raw.githubusercontent.com/FedericoGGM/agy-toolbar/main/uninstall.sh | bash"
