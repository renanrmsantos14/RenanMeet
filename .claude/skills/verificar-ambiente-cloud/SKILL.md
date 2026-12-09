---
name: verificar-ambiente-cloud
description: "Verifica o preparo da VM das sessões cloud do Claude Code: hook SessionStart (.claude/hooks/session-start.sh + .claude/settings.json) que roda scripts/cloud-setup.sh (pacotes de sistema, Rust, cargo fetch). Use após mudar esses arquivos, Cargo.lock/Cargo.toml de forma que afete a instalação, a lista de pacotes do ci.yml ou a seção 'Ambiente cloud' do CLAUDE.md."
---
# Verificar ambiente cloud (RenanMeet)

## Cobre
- `.github/workflows/cloud-setup.yml` (prova no Ubuntu 24.04 do GitHub, com sudo e apt), `scripts/cloud-setup.sh`, `scripts/testa-cloud-setup.sh`, `.claude/hooks/session-start.sh`, `.claude/settings.json` (hook `startup|resume`, timeout 600 s), seção "Ambiente cloud" do `CLAUDE.md`.
- Como funciona: o ambiente "Padrão" tem setup script vazio; o hook roda `cloud-setup.sh` só com `CLAUDE_CODE_REMOTE=true` (log em `/tmp/cloud-setup.log`, ou `$CLOUD_SETUP_LOG`). O script instala os pacotes do job `linux` do `ci.yml` (precisa de root ou `sudo -n`), exige cargo ≥ 1.85 (senão instala o stable pelo rustup em `~/.cargo/bin`), grava PATH e `CARGO_PROFILE_*_DEBUG=0` no `$CLAUDE_ENV_FILE`, faz `cargo fetch --locked` e `cargo metadata --offline`. Não compila.
- Ao mudar os pacotes do `ci.yml` (job linux), mude `PKGS` em `scripts/cloud-setup.sh`.

## Roteiro A — Linux limpo, sem compilar (qualquer máquina com rede; baixa ~650 MB)
1. `bash -n scripts/cloud-setup.sh && bash -n .claude/hooks/session-start.sh && python3 -c 'import json;json.load(open(".claude/settings.json"))'` → sem saída.
2. `free -m` (≥ 4 GB livres) e `bash scripts/testa-cloud-setup.sh <sufixo-do-projeto>` (HOME e pastas em `/tmp/cloud-renanmeet-<sufixo>`; `env -i`, sem cargo no PATH).
   Esperado: `run1 exit=0 | … Pronto.`; `run2 exit=0` (idempotente: `instalações do rustup: 1`, o 2º run não reinstala); `~/.bashrc/.profile alterados: 0`; `env file` com PATH do `.cargo/bin` e `CARGO_PROFILE_*_DEBUG=0` (cada execução acrescenta as linhas; o arquivo é novo a cada sessão); `stub apt exit=0` com a instalação dos 5 pacotes; `hook exit=0` com última linha `[cloud-setup] …`; `hook sem CLAUDE_CODE_REMOTE exit=0 | saída: 0 bytes`; `hook com falha forçada exit=0 | [cloud-setup] FALHOU`; `segredos nos logs: 0`.
3. Apague `/tmp/cloud-renanmeet-<sufixo>` ao terminar (≈ 650 MB).

## Roteiro B — definitivo, sessão cloud nova (depois do merge na `main`)
Só a `main` vale para sessões novas. Ambiente "Padrão", sem rodar o setup à mão. Confira:
- `/tmp/cloud-setup.log` com uma execução terminando em `[cloud-setup] Pronto.`, sem `ERRO`/`FALHOU`.
- `cargo --version` ≥ 1.85 sem ajuste de PATH; `dpkg -s libasound2-dev libxdo-dev libfontconfig1-dev libdbus-1-dev pkg-config` instalados.
- `cargo test --locked -p meet-core -p meet-app` verde (anote o tempo). Se compilar e passar, acrescente ao `CLAUDE.md` a linha `Roda na VM: cargo test, cargo check` com só o que foi provado; se falhar, anote o motivo (pacote, rede, memória) na seção.

## Armadilhas
- `cargo` de pacote do sistema pode ser velho (aqui o apt trouxe 1.75, que não lê `Cargo.lock` v4): por isso o mínimo de versão.
- Bash anterior a 4.4 estoura com array vazio sob `set -u` (a imagem cloud tem bash 5; não verificado em outras).
- Sem root nem `sudo -n` o script só avisa dos pacotes faltando; o build do `meet-app` falha sem eles (ALSA, fontconfig, xdo).
- `cargo fetch` baixa também crates só de Windows se faltar `--target`; o script limita ao `host` do `rustc -vV`.
- A rede da VM bloqueia alguns CDNs (Playwright). Aqui só `static.rust-lang.org`, `sh.rustup.rs`, `index.crates.io` e `static.crates.io` importam: não verificado na VM real.
