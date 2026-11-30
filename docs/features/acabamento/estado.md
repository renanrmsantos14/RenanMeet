# Acabamento do app (fonte, logo, animações, otimização)

- Nível: 2 (pedido amplo: identidade visual, todas as telas e desempenho)
- Etapa: 7 de 7 QA e merge
- Próximo passo: conferir no próximo build Windows (release.yml) o ícone do .exe, a bandeja e o carimbo de versão · com você
- Branch e PR: t3/app-completo-logo-animacoes · #13 (merge pedido por Renan em 30/11/2026, antes do teste no Windows)
- Protótipo: logo B, M feito de onda sonora (SVG em `assets/logo.svg`, a criar na tarefa 2)
- Go: 30/11/2026 09:12 por Renan (card)
- PROD: ainda não
- Atualizado: 30/11/2026 10:25

## Levantamento (fato verificado)
- Fonte hoje: nenhuma definida; o Slint usa a fonte do sistema (Linux: Noto Sans; Windows: Segoe UI).
- Fonte nos outros apps Renan não é uma só: RenanTalk `'Segoe UI Variable Text','Segoe UI',system-ui`; RenanDrop e RenanClip `system-ui, "Segoe UI", ...`; RenanCode `"Inter Variable", "Segoe UI", system-ui`.
- Logo: `assets/icone.png` é só um círculo azul (#5b8cff), sem marca.
- Animações: só `animate background 90ms` nos botões (`crates/meet-app/ui/app.slint:98`). Armadilha: `animation-tick()` redesenha a cada quadro; não usar.
- Desempenho já medido (PR #7): RAM parado 26,5 MB, executável 21,9 MiB, quadro 4–12 ms. Pendente conhecido: converter 1 h de áudio para tocar leva ~12 s.

## Decisões
| Data | Decisão | Por quê | Quem decidiu |
|---|---|---|---|
| 30/11/2026 | Fonte Inter embutida no executável | Igual ao RenanCode e idêntica em Linux e Windows | Renan (card) |
| 30/11/2026 | "Completo" = polimento das telas (ícones, estados vazio/carregando/erro, boas-vindas) + ícone em janela, bandeja, instalador e .exe | Escolha no card | Renan (card) |
| 30/11/2026 | Animações discretas, 150–250 ms, sem custo de CPU parado | Escolha no card | Renan (card) |
| 30/11/2026 | Otimização: tocar áudio sem esperar a conversão inteira (streaming) | Acaba com ~12 s de espera em 1 h | Renan (card) |
| 30/11/2026 | Logo B: M feito de onda sonora, gradiente #6f9bff→#3d6bf0 | Escolha entre 3 variações | Renan (card) |
| 30/11/2026 | Instalador fora de escopo: release entrega só o executável | Assumi; não existe instalador hoje | Claude (assumido) |

## Tarefas e provas
| # | Tarefa | Depende de | Cenário (ação → resultado) | Prova | Nível | Resultado |
|---|---|---|---|---|---|---|
| 0 | Prints e medidas de antes (`verificar-app`) | — | todas as telas, RAM, binário, quadro | `prints/antes-*.png` + números aqui | — | antes = prints de `docs/features/app-completo/prints` e `ui-rapida` (UI atual) e números do PR #7; não refeitos |
| 1 | Fonte Inter estática embutida + licença | 0 | cenário 1 | print com pesos | Sonnet | passou (local): `prints/t1-t2-fonte-logo.png`, pesos 400/600/800 distintos; Inter recortada para latim, 4 × 60 KB |
| 2 | Logo: SVG, PNG, ícone da janela, barra lateral, bandeja (normal/gravando), .ico no .exe (`winresource`) | 0 | cenários 2 e 3 | prints da janela e da bandeja; .exe: build Windows | Sonnet | passou (local) janela e barra lateral; bandeja: `prints/t2-bandeja.png` (pixels); .exe: não provado (sem MSVC) |
| 3 | Polimento: ícones nos botões, estados vazio/carregando/erro, boas-vindas | 1, 2 | cenários 5 e 6 | prints de cada estado | Sonnet | passou (local, Xvfb): `prints/t3-*.png` (ata, transcrição, falantes, vozes, ajustes, lista vazia, busca sem resultado, boas-vindas, processando, falhou, erro de banco, tema claro, 820 px). "Processando" sem botão (não existe cancelar); a 1180 px o título longo fica elidido |
| 4 | Animações discretas (abas, lista, diálogos, botões, gravar) | 3 | cenário 4 | gravação/prints + bench sem redesenho parado | Sonnet | passou (local): `prints/t4-dialogo-{gravar,apagar}.png`; bench: 0 quadros parado em 5 telas; CPU 0 ticks em 10 s; RSS 28,4–30,7 mil KB; medianas contra o HEAD: 1º quadro 27,2 ms (26,7), Transcrição 4,0 (3,9), rolar 1,8 (1,7), Ata 14,9 (12,4); executável 23,37 MiB. Não provado: o movimento (sem vídeo), o pulso de gravação (não gravo áudio real), Windows. `/code-review high` fica para a tarefa 6 |
| 5 | Player em fluxo: tocar enquanto converte | 0 (paralelo a 1–4) | cenário 7 | tempo até o 1º som em 1 h (seed_bench) | Sonnet | passou (local): ▶ em ~13 ms (antes 12–14 s); arrastar para 50:00 logo no início ~10 s; `cargo test -p meet-app` cobre alcançar o fim do convertido e cancelar. Revisão: áudio vazio vira erro; paplay com erro avisa e não pula ao fim; retomada sem amostra repetida |
| 6 | Medidas finais, revisão, `ux-audit` Fluxo, PR | 1–5 | cenário 8 | tabela antes/depois | Sonnet | passou (local): executável 23,36 MiB (≤ 23,5); RSS parado 28,4 MB sem seleção (≤ 30), 30,7 MB com a reunião de 1 h aberta; quadro: Ata 14,9 ms (acima dos 12 ms do cenário; antes 12,4), Transcrição 4,0, rolar 1,8; 0 redesenhos parado. Qualidade: 3 passadas de simplificação + `/code-review high --fix`; diálogo no fade não engole clique (`prints/q-clique-apos-fechar.png`). `ux-audit` Fluxo: Conditional Pass, 0 Critical/High (`.verificacao/2026-11-30-acabamento/ux/relatorio.md`) |

## Pendências e fora de escopo
- Aba Ata a 14,9 ms passa do limite de 12 ms do cenário 8 (antes 12,4): ainda fluido, mas fora do combinado.
- Folga do executável: 0,14 MiB para o limite de 23,5 MiB.
- Formatos não-Opus (wav, m4a, mp3, flac) convertem inteiros antes do play e não cancelam no meio.
- `build.rs` usa `date`: no Windows o carimbo da versão pode sair vazio.
- Boas-vindas aparece com o cofre indisponível e sem reuniões.
- UX (anteriores a este PR): transcrição tocando não rola até a fala atual; trocar de reunião e voltar zera a posição do player.
- Não provado: movimento das animações (sem vídeo), pulso de gravação, ícone do .exe e qualquer coisa no Windows.
- Instalador, funções novas, Android, cores do tema.
- Ícone do .exe: sem MSVC local; prova pelo build Windows.

## Retro
- Funcionou: subagentes em paralelo (UI × player) e merge sem retrabalho; bench e Xvfb deram números e prints sem pedir nada ao Renan.
- Armadilhas: renderizador por software do Slint não aplica peso de fonte variável (usar arquivos estáticos); escala ao apertar não funciona (encolher o fundo 1 px); `xdotool type` só chega com `--window`.
- Melhorar: medir a aba Ata no começo e travar o limite no bench; tocar áudio de teste sempre no null-sink.
