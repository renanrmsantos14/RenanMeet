# Transcrição e falantes mais fiéis

- Nível: 2 (mexe em Groq, transcrição, reagrupamento de vozes e captura do Windows; não cabe numa tarefa só)
- Etapa: 6 de 7 Revisar e verificar
- Próximo passo: CI verde no PR #17 e marcar pronto; depois QA e merge · com você
- Branch e PR: `t3/auditar-transcricao-falantes-reuniao` · [#17](https://github.com/renanrmsantos14/RenanMeet/pull/17)
- Protótipo: sem protótipo (não muda tela)
- Go: 01/12/2026 17:16 por Renan (clique no card do Go)
- PROD: ainda não
- Segurança: sem superfície tocada (nenhuma dependência nova; a chave da Groq não aparece em log, argumento nem no repo)
- Atualizado: 02/12/2026

## Origem: auditoria de uma reunião real (01/12/2026, 77 s, presencial, 2 falantes)
O áudio e o texto da reunião não entram no repo. Só os números:
- 0–46 s em silêncio quase digital (−80 a −90 dBFS); fala de 46 a 77 s, ~21 s em 15 turnos de 0,5–3 s.
- Tom de voz mediano por turno separa os dois falantes (≈120–140 Hz e ≈180–200 Hz); serviu de gabarito.
- 4 de 13 frases do Whisper cobriam turnos dos dois falantes e foram inteiras para um só.
- Alucinação no silêncio ("Obrigado." em 0–1 s, `no_speech_prob` 0,86) e frase com início em 30,0 s para fala que começa em 46,3 s.
- Microfone Realtek com aprimoramentos ligados (registro: `Disable_SysFx` vazio, APOs registrados) e modo bruto aceito pelo dispositivo (`RawProcessingSupported` verdadeiro). Agudos 22–30 dB abaixo dos graves.
- Groq real, 5 variações do mesmo áudio (whisper-large-v3, temperatura 0): o texto muda a cada variação nos trechos difíceis, sinal de que o gargalo do texto é a qualidade do áudio captado. Cortar o silêncio removeu a alucinação e acertou os tempos. Com `prompt`, o Whisper escreveu o próprio prompt no texto, inventou nomes e os tempos viraram grade de 1–2 s. FLAC no lugar de Opus: inconclusivo (uma amostra, sem gabarito do que foi dito).
- Reagrupamento reproduzido com o `meetcli diarize --speakers 2` no áudio real (14 s / 8 s, igual ao gravado no app): 3 turnos trocados contra o Sherpa e contra o tom de voz, 2,3 s de 19,8 s (11,6 %). Dois são trechos < 0,8 s que herdaram o vizinho (0,61 s e 0,78 s) e um é um trecho de 0,91 s agrupado errado pela impressão de voz. O Sherpa sozinho acertou os três.
- Tempo por palavra da Groq erra ±0,3–0,5 s: cortar palavra a palavra separa palavras soltas; por frase (pontuação ou pausa), com voto das palavras, acerta.

## Decisões
| Data | Decisão | Por quê | Quem decidiu |
|---|---|---|---|
| 01/12/2026 | Nos primeiros 45 s ninguém falou | A captura não perdeu fala; o problema do início é só o silêncio enviado ao Whisper | Renan |
| 01/12/2026 | Medir variações na Groq real com a chave salva no app, sem exibi-la | Comparar antes de mexer no código | Renan |
| 01/12/2026 | Escopo: todos os itens de código da auditoria | Card da auditoria | Renan |
| 01/12/2026 | Prompt de contexto fora do escopo | Na medição o Whisper escreveu o prompt no texto e inventou nomes | Renan |
| 01/12/2026 | FLAC fora por ora | Resultado inconclusivo sem gabarito; evita dependência nova sem ganho provado | Renan |
| 01/12/2026 | Renan grava dois testes de 30 s com texto conhecido (antes e depois do modo bruto) | Erro de palavras medido e prova da captura no notebook | Renan |
| 01/12/2026 | CI de PR no mesmo PR da feature | Hoje só existe o release manual | Renan |
| 01/12/2026 | Não cortar o silêncio antes de enviar; corrigir depois com a separação de vozes | Mesmo com tempo por palavra o Whisper estica a 1ª palavra sobre o silêncio (36,4–46,8 s); cortar o áudio arrisca perder fala baixa | Claude, confirmado pelo Renan no Go |
| 01/12/2026 | A pausa entre palavras só separa a frase quando os dois lados são de falantes diferentes | Na reunião real a pausa de 0,8 s partia "Bom dia" em duas linhas e deixava a 1ª palavra solta no silêncio | Claude |
| 01/12/2026 | Captura em modo bruto sai do diff e da spec | A medição refutou a hipótese: com o modo bruto ativo o piso continua em −84 dBFS e os agudos iguais. O filtro está abaixo da camada que o modo bruto desliga (provável: processamento do próprio dispositivo ou do fabricante, Dell com Waves e Realtek) | Claude, pela regra de prova; Renan pode reabrir |
| 01/12/2026 | CI: fica o da `main` (PR #19) | Conflito de arquivo novo dos dois lados; o da `main` cobre o cenário 8 | Claude |
| 02/12/2026 | Frase sem voz só se cola no vizinho quando a anterior ficou sem ponto final | A revisão achou que a junção sem limite dava a fala real sem voz ao vizinho, contra o cenário 3; a regra mantém "Bom dia" numa linha | Claude |
| 01/12/2026 | Limite do trecho curto fica em 0,8 s | Os três limites deram o mesmo resultado no áudio real: a impressão de voz já recusa menos de 1 s, então trecho de 0,8–1,0 s caía no vizinho sem aviso (era o terceiro turno trocado) | Claude |

## Tarefas e provas
| # | Tarefa | Depende de | Cenário (ação → resultado) | Prova | Nível | Resultado |
|---|---|---|---|---|---|---|
| 1 | CI de PR | — | 8: abrir PR → testes e build rodam | A `main` ganhou CI próprio no PR #19 durante a construção; no merge fiquei com ele (testes do núcleo e do app no Linux, `cargo check` do app no Windows). O `ci.yml` desta branch rodou verde uma vez antes do conflito | 4 | passou (pelo CI da main) |
| 2 | Groq com tempo por palavra e `no_speech_prob`: `groq.rs`, `tools/testaudio/groq_mock.py`. Sonnet | — | 4: resposta sem `words` → funciona por trecho | `cargo test -p meet-core --release groq`: 7 passaram | 4 | passou |
| 3 | Frases por falante, descarte de alucinação e palavra esticada: `transcribe.rs`, `pipeline.rs`. Sonnet | 2 | 1, 2 e 3 | testes unitários com os números do caso real (texto fictício) e a reunião real reprocessada numa cópia dos dados com o `meetcli` e a Groq real, comparada com o gabarito de tom. `cargo test ... transcribe`: 14 passaram. Reunião real na cópia: sem a linha inventada em 0–1 s, 1ª linha em 46,30 s (fala real 46,27 s), 13 linhas; 2 ainda no falante errado por causa do reagrupamento (tarefa 4) | 4 | passou |
| 4 | Trecho curto mantém o falante do Sherpa; medir o limite do trecho curto (0,8 / 1,0 / 1,2 s): `voice/refine.rs`. Sonnet | — | 5 e 7 | teste unitário; `meetcli diarize` no áudio real (hoje 2,3 s de 19,8 s trocados); `cargo test ... refine`: 3 passaram. `meetcli diarize` no áudio real contra o gabarito de tom: de 2,87 s para 0,57 s trocados em 19,78 s (14,5 % → 2,9 %), nenhum turno trocado; igual com limite 0,8 / 1,0 / 1,2 s (fica 0,8). Reunião real reprocessada na cópia: as 13 linhas no falante do gabarito. DER sintético no desktop Linux (main → branch, mesma rodada): online nº conhecido 0,3 → 0,4 %, online auto 0,6 → 0,5 %, canal único informado 6,7 → 7,5 %, canal único auto 7,6 → 8,4 %, todos dentro dos 3 pontos; voz conhecida e `e2e.sh` (22,8 s, pico 374 MB) passaram. Os sintéticos não têm turnos < 1 s | 4 | passou |
| 5 | Captura do microfone padrão em modo bruto (WASAPI) | 1 | 6 (retirado da spec) | Implementada por subagente Opus, compilou, 4 testes novos passaram e o modo bruto abriu de verdade (`microfone em modo bruto (WASAPI RAW)`). Medição com o mesmo binário, 14 s em cada modo: piso entre falas mediana −84 dBFS no bruto e −79 dBFS no modo atual; energia acima de 2 kHz igual nos dois (−24 e −21 dB em 2–4 kHz; −30 e −29 dB em 4–8 kHz). O gate e o abafamento não saem com o modo bruto | 4 | hipótese refutada; código fora do diff |
| 6 | Revisão do diff contra a spec, `qualidade-antes-do-pr`, `verificacao-manter`, PR | 1–5 | todos | `/code-review high --fix`: 3 correções (trecho sem palavras repetia o texto, ponto antes de aspas, frase completa sem voz colada no vizinho), cada uma com teste; 2 passadas de simplificação; `cargo test -p meet-core --release`: 73 passaram; reunião real reprocessada de novo: as mesmas 13 linhas. Skills `verificar-transcricao` e `verificar-diarizacao` atualizadas. CI: ver PR | — | passou (falta o CI) |

## Pendências e fora de escopo
- Prompt de contexto e FLAC: reavaliar quando houver gravação com texto conhecido.
- Cortar silêncio antes do envio à Groq: idem.
- Voz do dono: cadastrada pelo Renan em 01/12/2026 20:14; no reprocessamento a voz grave saiu como "Renan".
- Áudio abafado e com gate (maior causa do texto ruim): não se resolve por código no app. Testar com o Renan desligando a redução de ruído do microfone no aplicativo de áudio da Dell (Waves MaxxAudio / MyDell) e os "Aprimoramentos de áudio" do Windows, gravando 15 s antes e depois. O patch da captura bruta ficou guardado fora do repo, só nesta máquina.
- Teste de leitura com texto conhecido: deixou de ser prova da captura; continua útil para medir erro de palavras ao mexer no microfone.

## Retro
- A hipótese do modo bruto custou uma rodada de construção e medição: medir o microfone (piso e agudos) com o caminho já existente do Windows antes de implementar teria refutado antes.
- O gabarito por tom de voz destravou a prova em áudio real sem precisar transcrever à mão; vale repetir em novas auditorias.
- Os áudios sintéticos não cobrem turnos < 1 s; o caso que motivou a feature só aparece no teste unitário e na reunião real.
