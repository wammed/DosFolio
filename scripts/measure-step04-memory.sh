#!/usr/bin/env bash
# [Step 0.4 spike] Measure Electron + dosfolio-core memory footprint.
# Linux: PSS from /proc/<pid>/smaps_rollup
# macOS: Physical footprint from `footprint` (or `vmmap -summary`)
set -euo pipefail

OS="$(uname -s)"
if [[ "$OS" == "Linux" ]]; then
  echo "=== Memory (Linux PSS, KB) ==="
  total=0
  while read -r pid cmd; do
    if [[ -r "/proc/${pid}/smaps_rollup" ]]; then
      pss=$(awk '/^Pss:/ {print $2}' "/proc/${pid}/smaps_rollup")
      pss=${pss:-0}
      total=$((total + pss))
      printf "%-8s %10d KB (%6.1f MB)  %s\n" "$pid" "$pss" "$(awk "BEGIN{print $pss/1024}")" "$cmd"
    fi
  done < <(pgrep -af "electron|dosfolio-core" | grep -v "measure-step04-memory" | grep -v "pgrep")
  printf "TOTAL:   %10d KB (%6.1f MB)\n" "$total" "$(awk "BEGIN{print $total/1024}")"
elif [[ "$OS" == "Darwin" ]]; then
  echo "=== Memory (macOS Physical footprint) ==="
  while read -r pid cmd; do
    echo "--- PID $pid ($cmd) ---"
    if command -v footprint >/dev/null 2>&1; then
      footprint "$pid" 2>/dev/null | grep -i "phys_footprint" || true
    else
      vmmap -summary "$pid" 2>/dev/null | grep -i "Physical footprint" || true
    fi
  done < <(pgrep -fl "Electron|dosfolio-core" | grep -v "measure-step04-memory" | grep -v "pgrep")
else
  echo "Unsupported OS: $OS" >&2
  exit 1
fi
