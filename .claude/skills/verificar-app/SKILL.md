---
name: verificar-app
description: "Verifica o app desktop (Slint): lista, ata, player, falantes, vozes, ajustes, gravação, bandeja e atalho. Use após mudar crates/meet-app/** ou quando pedirem para testar a interface."
---
# Verificar app (RenanMeet)

Nunca grave reunião real: dados de demonstração com Groq falsa e áudio sintético.

1. `cargo build --release -p meet-app` (sem avisos) e `tools/testaudio/demo.sh /tmp/rm-demo` (precisa de `testdata/out/online_2.wav`, gerado por `tools/testaudio/gen.py`).
2. Xvfb: `Xvfb :97 -screen 0 1180x760x24 &`; abrir com
   `DISPLAY=:97 RENANMEET_DATA_DIR=/tmp/rm-demo RENANMEET_MODELS_DIR=$PWD/.cache/models RENANMEET_GROQ_KEY=chave-falsa target/release/renanmeet &`
3. Prints com `import -window root x.png`; cliques com `xdotool mousemove X Y click 1` (1180×760):
   1ª reunião da lista (150,215), abas Ata/Transcrição/Falantes (353/430/550, 105), navegação Reuniões/Vozes/Ajustes (66/158/243, 728),
   Gravar (152,82), play (357,706), Apagar (1120,39). Em janela estreita (`xdotool windowsize <id> 820 760`, sem gerenciador de janelas
   o app não muda de tamanho sozinho) as ações da reunião descem para uma segunda linha.
   Conferir: lista com busca, ata (resumo, decisões, tarefas clicáveis), transcrição com a frase ativa realçada ao tocar,
   clicar numa frase da transcrição toca dali (`pgrep paplay`, posição e frase realçada); renomear falante mantém a aba;
   falantes (nomear → "Salvar e lembrar"/"Só aqui"), vozes salvas (renomear, juntar, apagar), ajustes (chave, tema, autostart, limiar, LGPD),
   versão `vX.Y.Z · dd/mm/aaaa HH:mm` no canto em todas as telas, tema claro e escuro (campos legíveis nos dois).
   Estados: lista vazia ("Nenhuma reunião ainda"), busca sem resultado ("Nada encontrado"), erro de leitura do banco, ata/transcrição
   "Gerando…"/"Transcrevendo…" durante o processamento e "falhou" com "Tentar de novo"; player mostra "Preparando o áudio…" sem travar a janela.
4. Gravar: botão Gravar → "Começar a gravar" → indicador "Gravando · mm:ss" com níveis → Parar. A reunião aparece, vai para "processando"
   e termina em "pronta" (com Groq de verdade) ou "falhou" com a mensagem clara (chave falsa → 401). Nunca fica presa.
5. Overlays: clicar fora do diálogo fecha; Esc fecha os dois diálogos (gravação e apagar); apagar pede confirmação e a reunião continua se cancelar.
   Sem gerenciador de janelas o X não dá foco ao app: `xdotool windowfocus $(xdotool search --name RenanMeet | head -1)` antes de `key`/`type`; para digitar, clicar no campo antes.
   Instância única: rodar `target/release/renanmeet` de novo com o app aberto imprime "O RenanMeet já está aberto" e sai.
6. Atalho: `xdotool key ctrl+alt+r` abre o diálogo de gravação (ou para a gravação em curso).
7. Bandeja (Linux): `busctl --user get-property org.kde.StatusNotifierWatcher /StatusNotifierWatcher org.kde.StatusNotifierWatcher RegisteredStatusNotifierItems` lista `renanmeet`.
8. RAM: `ps -o rss= -C renanmeet` parado (medido 26,5 MB) e gravando (27,8 MB); processamento: `/usr/bin/time -f "%M KB" target/release/renanmeet process <id>` (medido 380 MB para 3 min, com Groq falsa).
9. Atualização (e2e local): `cargo run -p meet-core --example chave_release -- assinar SHA256SUMS` com a chave real em `MINISIGN_SECRET_KEY`
   (`~/.config/RenanMeet-release/release.key`; nunca imprimir). Servir em `python3 -m http.server` uma pasta com `releases/latest` (JSON com `tag_name` v9.9.9
   e `assets` apontando para o servidor), `renanmeet-linux-x86_64` (um script que grava um arquivo-prova), `SHA256SUMS` e `.minisig`.
   Copiar o binário para outra pasta e abrir com `RENANMEET_UPDATE_BASE=http://127.0.0.1:8765`; Ajustes → "Verificar agora" mostra "Versão 9.9.9 disponível",
   "Atualizar e reiniciar" troca o executável (sobra `renanmeet.old`) e o arquivo-prova aparece. Hash adulterado e chave errada: `cargo test -p meet-core update`.
   Durante gravação, cadastro de voz ou processamento o app recusa atualizar.
10. Windows: sem toolchain MSVC aqui, o app não é compilado nem testado — diga isso no PR.

## Desempenho (medição sem tela)
`cargo build --release -p meet-app --features bench`, depois `RENANMEET_DATA_DIR=<pasta> cargo run --release -p meet-core --example seed_bench`
(150 reuniões + uma de 1 h com 1.200 falas e áudio) e `RENANMEET_DATA_DIR=<pasta> RENANMEET_GROQ_KEY=x target/release/renanmeet bench [escala]`.
Referência (escala 1, este desktop): 1º quadro ~27 ms, aba Transcrição ~3 ms, rolar ~1,5 ms, marcar tarefa <1 ms, play com interface parada ~0,1 ms.
Algo na casa de 100 ms ou mais numa dessas linhas é regressão: lista sem `ListView`, recarga inteira do detalhe ou trabalho pesado na thread da UI.
Não use `animation-tick()` em indicador de andamento: redesenha a janela a cada quadro enquanto ele estiver visível.

## Protótipo da legenda ao vivo (docs/ao-vivo.md)
`cargo test -p meet-app --example legenda` (lógica: nome provisório até ~2 s de fala, voz desconhecida fica "Falante N",
tradução só depois da frase fechar, no máximo 3 frases). Prints no Xvfb: abrir `target/debug/examples/legenda --opaco --pular <s> [--idioma en|es] [--sem-original]`,
`xdotool windowmove <id> 150 460` e `import -window root`; para ter algo atrás, `display -title Chamada -geometry +0+0 <png>` antes
(`display -window root` não funciona no Xvfb). Sem compositor a transparência sai preta: por isso `--opaco`.
`pkill -x legenda` (nunca `pkill -f`, que mata o próprio shell se o comando contiver o nome).

## Armadilhas
- Clicar em "Começar a gravar" no desktop grava o microfone de verdade: pare na hora e apague a reunião de teste.
- `pkill renanmeet` antes de reabrir (o app fica na bandeja ao fechar a janela).
- Sem `zenity` o botão Importar avisa em vez de abrir o seletor.
- `RENANMEET_GROQ_KEY` tem precedência sobre o cofre: nunca grave a chave falsa em Ajustes.
