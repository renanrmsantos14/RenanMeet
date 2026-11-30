# Acabamento do app (fonte, logo, animações, otimização)

- Nível: 2 (pedido amplo: identidade visual, todas as telas e desempenho)
- Etapa: 5 de 7 Construir (tarefa 0)
- Próximo passo: tarefa 0, prints e medidas de antes · sozinho
- Branch e PR: t3/app-completo-logo-animacoes · ainda não
- Protótipo: logo B, M feito de onda sonora (SVG em `assets/logo.svg`, a criar na tarefa 2)
- Go: 30/11/2026 09:12 por Renan (card)
- PROD: ainda não
- Atualizado: 30/11/2026 09:12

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
| 0 | Prints e medidas de antes (`verificar-app`) | — | todas as telas, RAM, binário, quadro | `prints/antes-*.png` + números aqui | — | |
| 1 | Fonte Inter estática embutida + licença | 0 | cenário 1 | print com pesos | Sonnet | |
| 2 | Logo: SVG, PNG, ícone da janela, barra lateral, bandeja (normal/gravando), .ico no .exe (`winresource`) | 0 | cenários 2 e 3 | prints da janela e da bandeja; .exe: build Windows | Sonnet | |
| 3 | Polimento: ícones nos botões, estados vazio/carregando/erro, boas-vindas | 1, 2 | cenários 5 e 6 | prints de cada estado | Sonnet | |
| 4 | Animações discretas (abas, lista, diálogos, botões, gravar) | 3 | cenário 4 | gravação/prints + bench sem redesenho parado | Sonnet | |
| 5 | Player em fluxo: tocar enquanto converte | 0 (paralelo a 1–4) | cenário 7 | tempo até o 1º som em 1 h (seed_bench) | Sonnet | |
| 6 | Medidas finais, revisão, `ux-audit` Fluxo, PR | 1–5 | cenário 8 | tabela antes/depois | Sonnet | |

## Pendências e fora de escopo
- Instalador, funções novas, Android, cores do tema.
- Ícone do .exe: sem MSVC local; prova pelo build Windows.

## Retro
-
