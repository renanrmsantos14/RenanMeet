# Ata que pergunta de volta ("Ficou no ar")

- Nível: 2 (schema novo no SQLite local: coluna `minutes.gaps`; muda o JSON pedido à IA)
- Etapa: 7 de 7 Merge (concluída)
- Próximo passo: usar numa reunião real e conferir os avisos · com você
- Branch e PR: `t3/ata-ficou-no-ar-lacunas` (base `origin/main`) · https://github.com/renanrmsantos14/RenanMeet/pull/9 (merge autorizado pelo Renan em 30/11/2026)
- Protótipo: sem protótipo (seção nova no padrão das existentes da aba Ata)
- Go: 30/11/2026 01:01 pelo supervisor (thread de orquestração), em nome do Renan, que deixou a escolha da ideia e a execução autônoma com ele; PR só em rascunho
- PROD: 30/11/2026 08:00 · v0.0.3 (release no GitHub, assinado; a v0.0.2 saiu antes com o executável do Linux quebrado no Mint 22)
- Atualizado: 30/11/2026 08:06

## Decisões
| Data | Decisão | Por quê | Quem decidiu |
|---|---|---|---|
| 30/11/2026 | Detecção de valores e datas por análise de palavras em Rust, sem o crate `regex` | mesmo efeito para os padrões usados (R$, "reais", dd/mm, "dia N", dias da semana) e o executável não cresce | IA (autônoma) |
| 30/11/2026 | Contradição = dois valores (ou datas) diferentes em até 2 min (datas: 1 min), ditos por falantes diferentes ou na mesma fala com "ou"; valores só se próximos (maior ≤ 1,5× o menor) | dois valores quaisquer numa reunião longa não são contradição; o par próximo e em disputa é o sinal | IA (autônoma) |
| 30/11/2026 | Par já resolvido numa decisão ou tarefa (só um dos dois valores aparece nela) não vira aviso | a ata não deve perguntar o que a reunião já fechou | IA (autônoma) |
| 30/11/2026 | Lacuna vinda da IA só entra com horário válido da transcrição e, se citar valor ou data, esse valor tem de ter sido dito | evita aviso inventado; sem horário não há ▶ | IA (autônoma) |
| 30/11/2026 | Seção "Ficou no ar" logo depois do Resumo | é o que a pessoa precisa ver antes de confiar nas decisões e tarefas | IA (autônoma) |
| 30/11/2026 | Atas antigas ficam sem a seção até "Reprocessar" | não reescrever atas já salvas; a coluna nova entra vazia | IA (autônoma) |
| 30/11/2026 | Dia da semana sem "-feira" só conta depois de "na", "no", "até", "de", "ou", "próxima"… | "a segunda van", "quinta opção" são ordinais, não datas; "bom dia" e "dia, 3 vans" também não são data | IA (autônoma, após revisão) |
| 30/11/2026 | Até 12 avisos, ordenados pelo horário; os sem trecho vão por último | a seção é para conferir, não para listar tudo; acima disso a reunião pede reprocessar com outro olhar | IA (autônoma) |
| 30/11/2026 | Lacuna da IA repetida sai: mesma fala de um aviso da regra, mesmo texto, ou só cita os valores de uma disputa já apontada | evita "R$ 450 ou R$ 480?" duas vezes; duas lacunas da IA na mesma fala ficam | IA (autônoma, após code-review) |
| 30/11/2026 | Tipo da lacuna é `enum GapKind` (gravado como "valor", "data", "responsavel", "vago") | tipo digitado errado vira erro de compilação, não "Vago" silencioso | IA (autônoma, após /simplify) |
| 30/11/2026 | Versão sobe para 0.0.1 (`tools/versao.py bump`) | regra global de versão de build; o print mostra a versão nova | IA (autônoma) |

## Tarefas e provas
| # | Tarefa | Depende de | Cenário (ação → resultado) | Prova | Nível | Resultado |
|---|---|---|---|---|---|---|
| 1 | `gaps.rs`: valores, datas, tarefa sem responsável, validação da IA | - | transcrição fictícia com R$ 450 / R$ 480 → aviso "R$ 450 ou R$ 480?" no horário da 1ª fala | `cargo test -p meet-core gaps` | local | passou: 5 testes em `gaps` (57 no meet-core) |
| 2 | JSON `lacunas` no prompt e no parse da ata; coluna `gaps` com migração | 1 | banco antigo sem a coluna abre e salva/lê lacunas | `cargo test -p meet-core` | local | passou: `banco_antigo_ganha_a_coluna_gaps_sem_perder_a_ata` + `le_json_cercado_e_limpa_campos` |
| 3 | Seção "Ficou no ar" na aba Ata com ▶ que toca do trecho | 2 | clicar ▶ → player vai ao horário e toca | print antes/depois em Xvfb + `pgrep paplay` | local | passou: `prints/antes-ata.png`, `prints/depois-ata.png`, `prints/depois-play-0110.png` (clicar 01:10 → tocando em 01:12, um `paplay`) |
| 4 | Export Markdown com "Ficou no ar" | 2 | exportar → seção com `[mm:ss]` | `cargo test -p meet-core export` | local | passou: teste do export + `meetcli export demo-lacunas` |

## Pendências e fora de escopo
- Groq real: passou em 30/11/2026 com a reunião fictícia `seed_lacunas` (4 avisos certos, R$ 500 inventado fora); print `prints/prod-v003-ata-groq-real.png`, do executável da v0.0.3 baixado do release.
- Sem prova: áudio real (transcrição Whisper da Groq com voz), Windows rodando (só compila e passa nos testes no CI).
- Fora: legenda ao vivo (PR #8, outra branch); recalcular atas antigas sem reprocessar; Groq real (IA simulada).

## Retro
- A 1ª versão contava errado as palavras de "2 mil reais"; o teste de leitura pegou antes da UI.
- A revisão (karpathy e code-review) achou dois falsos positivos reais de produto: ordinais ("a segunda van") e "bom dia" virando data. Agora há teste para os dois.
- Ficou para depois: priorizar por tipo antes de cortar em 12; frações ("1/2") lidas como data; `user_version` no banco na próxima coluna nova.
