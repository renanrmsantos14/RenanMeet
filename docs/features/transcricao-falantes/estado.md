# Transcrição e falantes mais fiéis

- Nível: 2 (mexe em Groq, transcrição, reagrupamento de vozes e captura do Windows; não cabe numa tarefa só)
- Etapa: 5 de 7 Construir
- Próximo passo: tarefa 5 (captura em modo bruto) e DER sintético no desktop Linux · sozinho
- Branch e PR: `t3/auditar-transcricao-falantes-reuniao` · ainda não
- Protótipo: sem protótipo (não muda tela)
- Go: 01/12/2026 21:10 por Renan (clique no card do Go)
- PROD: ainda não
- Atualizado: 01/12/2026 21:05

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
| 01/12/2026 | Limite do trecho curto fica em 0,8 s | Os três limites deram o mesmo resultado no áudio real: a impressão de voz já recusa menos de 1 s, então trecho de 0,8–1,0 s caía no vizinho sem aviso (era o terceiro turno trocado) | Claude |

## Tarefas e provas
| # | Tarefa | Depende de | Cenário (ação → resultado) | Prova | Nível | Resultado |
|---|---|---|---|---|---|---|
| 1 | CI de PR: `.github/workflows/ci.yml` (testes do `meet-core` no Linux, build do app no Windows com o `.exe` como artefato). Sessão principal | — | 8: abrir PR → testes e build rodam | execução verde no PR | 4 | pendente |
| 2 | Groq com tempo por palavra e `no_speech_prob`: `groq.rs`, `tools/testaudio/groq_mock.py`. Sonnet | — | 4: resposta sem `words` → funciona por trecho | `cargo test -p meet-core --release groq`: 7 passaram | 4 | passou |
| 3 | Frases por falante, descarte de alucinação e palavra esticada: `transcribe.rs`, `pipeline.rs`. Sonnet | 2 | 1, 2 e 3 | testes unitários com os números do caso real (texto fictício) e a reunião real reprocessada numa cópia dos dados com o `meetcli` e a Groq real, comparada com o gabarito de tom. `cargo test ... transcribe`: 14 passaram. Reunião real na cópia: sem a linha inventada em 0–1 s, 1ª linha em 46,30 s (fala real 46,27 s), 13 linhas; 2 ainda no falante errado por causa do reagrupamento (tarefa 4) | 4 | passou |
| 4 | Trecho curto mantém o falante do Sherpa; medir o limite do trecho curto (0,8 / 1,0 / 1,2 s): `voice/refine.rs`. Sonnet | — | 5 e 7 | teste unitário; `meetcli diarize` no áudio real (hoje 2,3 s de 19,8 s trocados); `cargo test ... refine`: 3 passaram. `meetcli diarize` no áudio real contra o gabarito de tom: de 2,87 s para 0,57 s trocados em 19,78 s (14,5 % → 2,9 %), nenhum turno trocado; igual com limite 0,8 / 1,0 / 1,2 s (fica 0,8). Reunião real reprocessada na cópia: as 13 linhas no falante do gabarito. DER sintético no desktop Linux: pendente | 4 | passou (falta o DER) |
| 5 | Captura do microfone padrão em modo bruto (WASAPI), com volta para a captura atual: `audio/capture_win.rs`, `Cargo.toml`. Opus | 1 | 6 | build do Windows no CI; duas gravações do Renan lendo o mesmo texto (release atual e artefato do PR): espectro e erro de palavras na Groq | 5 | pendente |
| 6 | Revisão do diff contra a spec, `qualidade-antes-do-pr`, `verificacao-manter`, PR | 1–5 | todos | tabela preenchida e CI verde | — | pendente |

## Pendências e fora de escopo
- Prompt de contexto e FLAC: reavaliar quando houver gravação com texto conhecido.
- Cortar silêncio antes do envio à Groq: idem.
- Cadastro da voz do dono no app (nenhuma voz salva hoje): ação do Renan, sem código.

## Retro
-
