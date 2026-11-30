# Acabamento do app (fonte, logo, animações, otimização)

- Nível: 2 (pedido amplo: identidade visual, todas as telas e desempenho)
- Etapa: 2 de 7 Protótipo (logo)
- Próximo passo: Renan escolhe a variação de logo · com você
- Branch e PR: t3/app-completo-logo-animacoes · ainda não
- Protótipo: pendente
- Go: pendente
- PROD: ainda não
- Atualizado: 30/11/2026 09:07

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

## Tarefas e provas
| # | Tarefa | Depende de | Cenário (ação → resultado) | Prova | Nível | Resultado |
|---|---|---|---|---|---|---|

## Pendências e fora de escopo
-

## Retro
-
