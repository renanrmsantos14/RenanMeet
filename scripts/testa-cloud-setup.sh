#!/usr/bin/env bash
# Teste do preparo da VM cloud em Linux "limpo" (HOME e pastas descartáveis, sem cargo no PATH).
# Uso: scripts/testa-cloud-setup.sh [sufixo]   (cria /tmp/cloud-renanmeet-<sufixo>-*)
# Prova: instala o toolchain no HOME limpo e roda só `cargo --version` + `cargo fetch`/`metadata`;
# não compila o projeto. Baixa o toolchain (~150 MB) e as crates (~centenas de MB).
set -uo pipefail
SUF="${1:-teste}"
REPO="$(git rev-parse --show-toplevel)"
T="/tmp/cloud-renanmeet-$SUF"
rm -rf "$T"; mkdir -p "$T/home" "$T/repo" "$T/stubs"
(cd "$REPO" && git ls-files -z --cached --others --exclude-standard | tar --null -T - -cf - 2>/dev/null) | tar -xf - -C "$T/repo"
P=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
run() { env -i HOME="$T/home" PATH="$P" TMPDIR="$T" CLOUD_SETUP_LOG="$T/hook.log" "$@"; }
out() { echo "$1"; }

: > "$T/setup.log"
( cd "$T/repo" && run CLAUDE_ENV_FILE="$T/env" bash scripts/cloud-setup.sh >> "$T/setup.log" 2>&1 )
out "run1 exit=$? | $(grep '^\[cloud-setup\]' "$T/setup.log" | tail -1)"
( cd "$T/repo" && run CLAUDE_ENV_FILE="$T/env" bash scripts/cloud-setup.sh >> "$T/setup.log" 2>&1 )
out "run2 exit=$? | $(grep '^\[cloud-setup\]' "$T/setup.log" | tail -1)"
out "instalações do rustup: $(grep -c 'Instalando o Rust' "$T/setup.log") (esperado 1)"
out "~/.bashrc/.profile alterados: $(ls "$T/home"/.bashrc "$T/home"/.profile 2>/dev/null | wc -l) (esperado 0)"
out "env file: $(sort -u "$T/env" | tr '\n' ';')"
out "shell novo: $(env -i HOME="$T/home" PATH="$P" bash -c ". $T/env; cargo --version")"

# pacotes faltando com sudo disponível: usa stubs de sudo/apt-get/dpkg para provar o caminho de instalação
cat > "$T/stubs/dpkg" <<'S'
#!/bin/sh
exit 1
S
cat > "$T/stubs/sudo" <<'S'
#!/bin/sh
[ "$1" = "-n" ] && shift
[ "$1" = "true" ] && exit 0
exec "$@"
S
cat > "$T/stubs/apt-get" <<'S'
#!/bin/sh
echo "apt-get $*" >> "$APT_LOG"
S
chmod +x "$T/stubs/"*
( cd "$T/repo" && run PATH="$T/stubs:$P" APT_LOG="$T/apt.log" bash scripts/cloud-setup.sh > "$T/apt.out" 2>&1 )
out "stub apt exit=$? | $(grep -c 'install -y' "$T/apt.log") instalação(ões) com: $(grep 'install -y' "$T/apt.log" | grep -o 'libasound2-dev.*')"

# hook
( cd "$T/repo" && run CLAUDE_CODE_REMOTE=true CLAUDE_PROJECT_DIR="$T/repo" CLAUDE_ENV_FILE="$T/env2" bash .claude/hooks/session-start.sh > "$T/h1.out" 2>&1 )
out "hook exit=$? | $(tail -1 "$T/h1.out")"
( cd "$T/repo" && run CLAUDE_PROJECT_DIR="$T/repo" bash .claude/hooks/session-start.sh > "$T/h2.out" 2>&1 )
out "hook sem CLAUDE_CODE_REMOTE exit=$? | saída: $(wc -c < "$T/h2.out") bytes"
mv "$T/repo/Cargo.lock" "$T/repo/Cargo.lock.x"
( cd "$T/repo" && run CLAUDE_CODE_REMOTE=true CLAUDE_PROJECT_DIR="$T/repo" bash .claude/hooks/session-start.sh > "$T/h3.out" 2>&1 )
out "hook com falha forçada exit=$? | $(head -1 "$T/h3.out")"
out "segredos nos logs: $(cat "$T/hook.log" "$T"/*.out "$T/setup.log" 2>/dev/null | grep -ciE 'ghp_|ghs_|_authToken|api[_-]?key=')"
