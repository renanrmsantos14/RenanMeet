#!/bin/bash
# SessionStart: prepara a VM das sessões cloud do Claude Code (Rust, pacotes de sistema, crates).
# Roda aqui, e não no setup script do ambiente (que fica vazio), porque as variáveis do ambiente
# só existem dentro da sessão. Fora da nuvem (CLAUDE_CODE_REMOTE ≠ true) não faz nada.
set -uo pipefail
[ "${CLAUDE_CODE_REMOTE:-}" = "true" ] || exit 0

cd "${CLAUDE_PROJECT_DIR:-$(dirname "$0")/../..}"
LOG="${CLOUD_SETUP_LOG:-/tmp/cloud-setup.log}"
if bash scripts/cloud-setup.sh >> "$LOG" 2>&1; then
  grep '^\[cloud-setup\]' "$LOG" | tail -1
else
  # Não bloqueia a sessão: o resumo entra no contexto para a sessão relatar e corrigir.
  echo "[cloud-setup] FALHOU (exit $?). Últimas linhas de $LOG:"
  grep -v -i 'authtoken' "$LOG" | tail -15
fi
exit 0
