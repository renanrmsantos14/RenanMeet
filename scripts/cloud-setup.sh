#!/usr/bin/env bash
# Prepara a VM das sessões cloud do Claude Code para o RenanMeet (Rust + Slint + ALSA).
# Quem chama é o hook SessionStart (.claude/hooks/session-start.sh), dentro da sessão.
# Faz: pacotes de sistema que o CI também instala, toolchain Rust stable (rustup, se faltar),
# PATH do cargo no $CLAUDE_ENV_FILE e `cargo fetch`. Não compila nada: o build pesado é por demanda.
# Idempotente; não usa segredo nenhum (crates.io é público).
set -euo pipefail
log() { printf '\n[cloud-setup] %s\n' "$*"; }

ROOT="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
cd "$ROOT"
[ -f Cargo.toml ] || { echo "[cloud-setup] ERRO: Cargo.toml não encontrado em $ROOT." >&2; exit 1; }

# ---------- Pacotes de sistema (mesma lista do job linux do .github/workflows/ci.yml) ----------
PKGS=(libasound2-dev libdbus-1-dev libxdo-dev libfontconfig1-dev pkg-config)
MISSING=()
for p in "${PKGS[@]}"; do
  dpkg -s "$p" >/dev/null 2>&1 || MISSING+=("$p")
done
if [ "${#MISSING[@]}" -gt 0 ]; then
  SUDO=()
  if [ "$(id -u)" -ne 0 ]; then
    if command -v sudo >/dev/null && sudo -n true 2>/dev/null; then SUDO=(sudo -n); else SUDO=(); fi
  fi
  if [ "$(id -u)" -eq 0 ] || [ "${#SUDO[@]}" -gt 0 ]; then
    log "Instalando pacotes de sistema: ${MISSING[*]}"
    "${SUDO[@]}" apt-get update -qq || log "AVISO: apt-get update falhou; tentando instalar mesmo assim"
    "${SUDO[@]}" env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends "${MISSING[@]}"
  else
    log "AVISO: faltam ${MISSING[*]} e não há root/sudo; o build do meet-app vai falhar sem eles"
  fi
fi

# ---------- Rust ----------
# Um cargo de pacote do sistema costuma ser velho (o Cargo.lock v4 pede 1.78+): exige o mínimo abaixo,
# senão instala o stable pelo rustup em ~/.cargo/bin, que fica na frente do PATH.
MIN_MINOR=85
export PATH="$HOME/.cargo/bin:$PATH"
cargo_minor() { cargo --version 2>/dev/null | sed -n 's/^cargo 1\.\([0-9]*\)\..*/\1/p'; }
CUR="$(cargo_minor || true)"
if [ -z "$CUR" ] || [ "$CUR" -lt "$MIN_MINOR" ]; then
  if command -v rustup >/dev/null; then
    log "Atualizando o Rust stable (rustup, perfil minimal)"
    rustup toolchain install stable --profile minimal --no-self-update >/dev/null
    rustup default stable >/dev/null
  else
    log "Instalando o Rust stable (rustup, perfil minimal)"
    curl -fsSL --proto '=https' --tlsv1.2 https://sh.rustup.rs -o "${TMPDIR:-/tmp}/rustup-init.sh"
    sh "${TMPDIR:-/tmp}/rustup-init.sh" -y --profile minimal --default-toolchain stable --no-modify-path >/dev/null
    rm -f "${TMPDIR:-/tmp}/rustup-init.sh"
  fi
  hash -r
fi
[ "$(cargo_minor)" -ge "$MIN_MINOR" ] || { echo "[cloud-setup] ERRO: cargo $(cargo --version) abaixo de 1.$MIN_MINOR." >&2; exit 1; }
log "$(cargo --version) / $(rustc --version)"
# clippy só se o rustup existir e o componente faltar (o CI do projeto não usa; é conveniência)
if command -v rustup >/dev/null && ! rustup component list --installed 2>/dev/null | grep -q '^clippy'; then
  rustup component add clippy >/dev/null 2>&1 || log "AVISO: clippy não instalado (rede?)"
fi

# O shell da sessão não lê ~/.bashrc: PATH e perfil enxuto (igual ao CI) vão pelo arquivo de ambiente.
if [ -n "${CLAUDE_ENV_FILE:-}" ]; then
  {
    echo "export PATH=\"$HOME/.cargo/bin:\$PATH\""
    echo "export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0"
  } >> "$CLAUDE_ENV_FILE"
fi

# ---------- Dependências (só baixa; não compila) ----------
cargo fetch --locked --target x86_64-unknown-linux-gnu
cargo metadata --locked --offline --format-version 1 --filter-platform x86_64-unknown-linux-gnu >/dev/null

log "Pronto."
