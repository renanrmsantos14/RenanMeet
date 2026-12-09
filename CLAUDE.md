# RenanMeet

App desktop (Linux e Windows) em Rust + Slint: grava reuniões, transcreve (Groq) e gera a ata. Crates: `meet-core` (núcleo, CLI `meetcli`) e `meet-app` (janela). README tem o fluxo e como instalar.

## Ambiente cloud

- Sessão cloud usa o ambiente "Padrão" de claude.ai/code (sem variável nem segredo novo). O setup script do ambiente fica vazio: o preparo roda no hook SessionStart (`.claude/hooks/session-start.sh` → `scripts/cloud-setup.sh`, log em `/tmp/cloud-setup.log`). Ele instala os pacotes de sistema do CI (`libasound2-dev`, `libdbus-1-dev`, `libxdo-dev`, `libfontconfig1-dev`, `pkg-config`), o Rust stable pelo rustup (se o `cargo` da imagem for anterior a 1.85) e baixa as crates (`cargo fetch --locked`); não compila nada. Pronto = `/tmp/cloud-setup.log` termina em `[cloud-setup] Pronto.`.
- Provado só numa máquina Linux (HOME limpo): instala o toolchain, `cargo --version`, `cargo fetch`/`cargo metadata`. **Não verificado:** compilar e testar na VM cloud real (só dá para provar depois do merge, na primeira sessão cloud).
- Não verificável na nuvem: janela do app, bandeja e atalho global, gravação e áudio (mic e áudio do sistema, PipeWire/Pulse), reunião real de áudio e vídeo, Groq real (chave), cofre do sistema, instalador/autoatualização, Windows (MSVC), qualquer coisa que peça login.
- Proibido na nuvem: release e publicação (`release.yml`, `tools/versao.py`, `gh release`, minisign), tocar em `MINISIGN_SECRET_KEY` ou em qualquer chave (Groq incluída), `git push` na `main`.
- Local: `cargo test`, `cargo check` e `cargo build` do workspace continuam permitidos nesta máquina até a primeira sessão cloud provar o build na VM; então acrescente aqui a linha `Roda na VM: …` com o que foi provado (isso faz o hook global barrar cargo local). Detalhes: skill `verificar-ambiente-cloud`.
