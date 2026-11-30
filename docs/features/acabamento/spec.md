# Spec: acabamento do app

**Objetivo:** o RenanMeet com cara de produto: fonte Inter, logo próprio em todo lugar, animações discretas, telas polidas, e o áudio tocando na hora, sem piorar RAM, CPU parado e tamanho.

**Fora de escopo:** funções novas; instalador (hoje o release entrega só o executável, sem instalador: o ícone vai no .exe); Android; mudar cores do tema; animações contínuas (`animation-tick()`).

## Cenários de aceite (ação → resultado)
1. Abrir o app no Linux e no Windows → todo texto em Inter, nos pesos 400/600/700/800 (pesos distintos visíveis no print).
2. Abrir o app → logo B (M de onda sonora) na barra lateral, no ícone da janela e na bandeja; gravando, o ícone da bandeja muda para a variante vermelha.
3. Build Windows → `renanmeet.exe` mostra o logo no Explorer e na barra de tarefas.
4. Trocar de aba, selecionar reunião, abrir/fechar diálogo, passar o mouse e apertar botão → transição de 150–250 ms; parado, nenhum redesenho contínuo.
5. Botões principais com ícone; lista vazia, busca sem resultado, processando e erro com estado próprio (ícone, texto, ação).
6. Primeiro uso (sem chave Groq e sem reuniões) → tela de boas-vindas que leva a colar a chave e gravar a primeira reunião.
7. Apertar ▶ numa reunião de 1 h → o som começa em menos de 1 s (hoje ~12 s); arrastar a barra para um ponto ainda não convertido espera só até ele.
8. Medidas depois ≤ antes + margem: RAM parado ≤ 30 MB, executável ≤ 23,5 MiB, quadro ≤ 12 ms.

## Dados e o que depende do que muda
- Sem banco, schema ou Dataverse. Arquivos: `crates/meet-app/ui/app.slint`, `src/tray.rs`, `src/player.rs`, `src/main.rs` (preparo do áudio, linhas ~455–480), `build.rs`, `crates/meet-core/src/audio/decode.rs` (leitura em fluxo, usada também por transcrição e vozes: a função atual fica e ganha uma irmã), `assets/`.
- Dependentes: `bench` (`--features bench`) e a skill `verificar-app` medem a UI; `release.yml` empacota o .exe.

## Riscos
- O renderizador por software do Slint pode não aplicar pesos de fonte variável: embutir arquivos estáticos (Regular, SemiBold, Bold, ExtraBold), licença OFL junto.
- Ícone do .exe só se prova num build Windows (sem MSVC local): CI ou máquina Windows.

## Irreversível
- Nada.
