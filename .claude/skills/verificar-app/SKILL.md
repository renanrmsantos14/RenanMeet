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
   1ª reunião da lista (150,215), abas Ata/Transcrição/Falantes (397/531/665, 100), navegação Reuniões/Vozes/Ajustes (66/158/243, 728),
   Gravar (152,82), play (357,706), Apagar (1115,39), busca (150,130), "Tema escuro" em Ajustes (363,244). Em janela estreita (`xdotool windowsize <id> 820 760`, sem gerenciador de janelas
   o app não muda de tamanho sozinho) as ações da reunião descem para uma segunda linha.
   Conferir: lista com busca, ata (resumo, decisões, tarefas clicáveis), transcrição com a frase ativa realçada ao tocar,
   clicar numa frase da transcrição toca dali (`pgrep paplay`, posição e frase realçada); renomear falante mantém a aba;
   falantes (nomear → "Salvar e lembrar"/"Só aqui"), vozes salvas (renomear, juntar, apagar), ajustes (chave, tema, autostart, limiar, LGPD),
   versão `vX.Y.Z · dd/mm/aaaa HH:mm` no canto em todas as telas, tema claro e escuro (campos legíveis nos dois).
   Estados: lista vazia ("Nenhuma reunião ainda"), busca sem resultado ("Nada encontrado"), erro de leitura do banco, ata/transcrição
   "Gerando…"/"Transcrevendo…" durante o processamento e "falhou" com "Tentar de novo"; player mostra "Preparando o áudio…" sem travar a janela.
   Primeiro uso (pasta vazia e sem `RENANMEET_GROQ_KEY`): boas-vindas com "Colar a chave Groq" (abre Ajustes); com chave ou com reuniões, não aparece.
   Sem tocar no cofre nem na bandeja reais: `env -u WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent` na linha de abrir (Ajustes mostra "Cofre indisponível").
   Forçar estados em `<dados>/renanmeet.db` (tabelas `meeting`, `segment`, `minutes`, `task`): `stage='failed'` com `error`; `stage='processing'` só com o app já aberto
   (a abertura reinicia o estágio); erro de leitura: `alter table meeting rename to meeting_x`, digitar na busca, desfazer e "Tentar de novo".
   Player em fluxo (reunião longa do `seed_bench`): o ▶ toca em menos de 1 s; arrastar para um ponto ainda não convertido mostra
   "Preparando o áudio…" e toca dali quando a conversão chega; trocar de reunião no meio não deixa `play-*.raw` em `<dados>/tmp`
   (`cargo test -p meet-app` cobre o `paplay` alcançando o fim do que já foi convertido).
3b. "Ficou no ar": dados de `seed_lacunas` com a ata gerada (ver `verificar-transcricao`). Na aba Ata, a caixa amarela vem logo após o Resumo
   com a contagem, rótulo do tipo e pílula "▶ mm:ss"; clicar na pílula (ou na linha) toca daquele ponto (`pgrep paplay`, player no horário),
   inclusive com o áudio já tocando (pula, sem abrir 2º `paplay`). Lacuna sem trecho mostra "sem trecho" e não é clicável.
   Conferir contraste do rótulo no tema claro (`Theme.warn-text`) e a janela estreita (820).
4. Gravar: botão Gravar → "Começar a gravar" → indicador "Gravando · mm:ss" com níveis → Parar. A reunião aparece, vai para "processando"
   e termina em "pronta" (com Groq de verdade) ou "falhou" com a mensagem clara (chave falsa → 401). Nunca fica presa.
5. Overlays: clicar fora do diálogo fecha; Esc fecha os dois diálogos (gravação e apagar); apagar pede confirmação e a reunião continua se cancelar.
   Durante o fade de saída (180 ms) o diálogo não engole clique: `xdotool mousemove <Cancelar> click 1 sleep 0.05 mousemove <item da lista> click 1` seleciona a reunião.
   `paplay` que sai com erro (sem servidor de som) mostra o aviso "o áudio parou" e mantém a posição; não pode pular para o fim.
   Para não tocar nos alto-falantes reais, crie o null-sink antes de apertar ▶ (veja Referências).
   Sem gerenciador de janelas o X não dá foco ao app: `xdotool windowfocus $(xdotool search --name RenanMeet | head -1)` antes de `key`/`type`; para digitar, clicar no campo antes.
   Instância única: rodar `target/release/renanmeet` de novo com o app aberto imprime "O RenanMeet já está aberto" e sai.
6. Atalho: `xdotool key ctrl+alt+r` abre o diálogo de gravação (ou para a gravação em curso).
6b. Animações (150–250 ms, sempre finitas): abas, realce da lista, botões, diálogos e troca de tela. Parado não pode redesenhar:
   o `bench` imprime "parado em …: 0 quadros em 1 s · animação ativa: false".
7. Bandeja (Linux): `busctl --user get-property org.kde.StatusNotifierWatcher /StatusNotifierWatcher org.kde.StatusNotifierWatcher RegisteredStatusNotifierItems` lista `renanmeet`.
8. RAM: `ps -o rss= -C renanmeet` parado (medido 26,5 MB) e gravando (27,8 MB); processamento: `/usr/bin/time -f "%M KB" target/release/renanmeet process <id>` (medido 380 MB para 3 min, com Groq falsa).
9. Atualização (e2e local): `cargo run -p meet-core --example chave_release -- assinar SHA256SUMS` com a chave real em `MINISIGN_SECRET_KEY`
   (`~/.config/RenanMeet-release/release.key`; nunca imprimir). Servir em `python3 -m http.server` uma pasta com `releases/latest` (JSON com `tag_name` v9.9.9
   e `assets` apontando para o servidor), `renanmeet-linux-x86_64` (um script que grava um arquivo-prova), `SHA256SUMS` e `.minisig`.
   Copiar o binário para outra pasta e abrir com `RENANMEET_UPDATE_BASE=http://127.0.0.1:8765`; Ajustes → "Verificar agora" mostra "Versão 9.9.9 disponível",
   "Atualizar e reiniciar" troca o executável (sobra `renanmeet.old`) e o arquivo-prova aparece. Hash adulterado e chave errada: `cargo test -p meet-core update`.
   Durante gravação, cadastro de voz ou processamento o app recusa atualizar.
   Popup da atualização: durante o download a janela some e entra o popup (`--update-splash`, cópia do exe em
   `$TMPDIR/renanmeet-atualizacao`) com "Baixando a vX · N%"; ele fecha quando a versão nova abre (apaga `atualizando.txt` da
   pasta de dados) ou, se falhar, a janela volta com o aviso. Só o popup: `printf 'Baixando a v9.9.9 · 42%%\n0.42\n' > /tmp/est.txt;
   target/debug/renanmeet --update-splash --estado=/tmp/est.txt` (apagar o arquivo fecha; clique também). Animação: `cargo test -p meet-app splash`.
10. Windows: sem toolchain MSVC aqui, o app não é compilado nem testado — diga isso no PR.

## Desempenho (medição sem tela)
`cargo build --release -p meet-app --features bench`, depois `RENANMEET_DATA_DIR=<pasta> cargo run --release -p meet-core --example seed_bench`
(150 reuniões + uma de 1 h com 1.200 falas e áudio) e `RENANMEET_DATA_DIR=<pasta> RENANMEET_GROQ_KEY=x target/release/renanmeet bench [escala]`.
Referência (escala 1, este desktop): 1º quadro ~27 ms, aba Ata ~14 ms, aba Transcrição ~4 ms, rolar ~1,7 ms, marcar tarefa ~1 ms, play com interface parada ~0,1 ms
(medidos depois das animações de entrada; com a máquina carregada os números dobram: compare com o HEAD na mesma hora).
Player: áudio de 1 h pronto e `paplay` iniciado em ~13 ms; arrastar para 50:00 logo no começo ~10 s (a conversão inteira leva ~12 s).
O bench toca o áudio sintético: para não sair som, `M=$(pactl load-module module-null-sink sink_name=rm_bench_null)`,
rodar com `PULSE_SINK=rm_bench_null` e depois `pactl unload-module $M`.
Algo na casa de 100 ms ou mais numa dessas linhas é regressão: lista sem `ListView`, recarga inteira do detalhe ou trabalho pesado na thread da UI.
Não use `animation-tick()` em indicador de andamento: redesenha a janela a cada quadro enquanto ele estiver visível.

## Importar (seletor e arrastar)
- Seletor: Importar (240,33) abre o zenity com `--multiple`; `ctrl+l`, digitar a pasta, Enter, `ctrl+a`, Enter → diálogo "Importar N áudios".
- Arrastar no Xvfb (tela 1600×800 para caber a origem ao lado): `DISPLAY=:97 python3 tools/testaudio/arrastar.py a.wav b.wav notas.txt &` abre um botão GTK em (1300,100);
  `xdotool mousemove 1400 160 mousedown 1 sleep 0.2 mousemove 1370 170 sleep 0.2`, depois movimentos com `sleep 0.15` até ~(700,400): aparece "Solte para importar"; `mouseup 1` → diálogo com os áudios e aviso "Ignorado (não é áudio): notas.txt".
- Diálogo: Online/Presencial e nº de participantes valem para todos os arquivos; Cancelar não cria nada.
- Depois de Importar: uma reunião por arquivo, a 1ª processa e as outras ficam "na fila" (`stage=recorded`) até a anterior terminar (com chave falsa, todas terminam em "falhou" com 401, uma depois da outra).
- No Wayland puro o winit 0.30 não entrega arquivo solto: só dá para provar no X11 e no Windows.

## Armadilhas
- Clicar em "Começar a gravar" no desktop grava o microfone de verdade: pare na hora e apague a reunião de teste.
- Antes de reabrir, encerre pelo PID guardado ao iniciar (`kill $PID`; o app fica na bandeja ao fechar a janela). Nunca mate por nome.
- Sem `zenity` o botão Importar avisa em vez de abrir o seletor.
- `RENANMEET_GROQ_KEY` tem precedência sobre o cofre: nunca grave a chave falsa em Ajustes.
