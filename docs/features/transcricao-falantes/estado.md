# Transcrição e falantes mais fiéis

- Nível: 2 (mexe em Groq, transcrição, reagrupamento de vozes e captura do Windows; não cabe numa tarefa só)
- Etapa: 3 de 7 Spec e plano
- Próximo passo: reproduzir o item 4 (trecho curto) com o `meetcli` no áudio real e fechar o plano · sozinho
- Branch e PR: `t3/auditar-transcricao-falantes-reuniao` · ainda não
- Protótipo: sem protótipo (não muda tela)
- Go: pendente
- PROD: ainda não
- Atualizado: 01/12/2026 20:40

## Origem: auditoria de uma reunião real (01/12/2026, 77 s, presencial, 2 falantes)
O áudio e o texto da reunião não entram no repo. Só os números:
- 0–46 s em silêncio quase digital (−80 a −90 dBFS); fala de 46 a 77 s, ~21 s em 15 turnos de 0,5–3 s.
- Tom de voz mediano por turno separa os dois falantes (≈120–140 Hz e ≈180–200 Hz); serviu de gabarito.
- 4 de 13 frases do Whisper cobriam turnos dos dois falantes e foram inteiras para um só.
- Alucinação no silêncio ("Obrigado." em 0–1 s, `no_speech_prob` 0,86) e frase com início em 30,0 s para fala que começa em 46,3 s.
- Microfone Realtek com aprimoramentos ligados (registro: `Disable_SysFx` vazio, APOs registrados) e modo bruto aceito pelo dispositivo (`RawProcessingSupported` verdadeiro). Agudos 22–30 dB abaixo dos graves.
- Groq real, 5 variações do mesmo áudio (whisper-large-v3, temperatura 0): o texto muda a cada variação nos trechos difíceis, sinal de que o gargalo do texto é a qualidade do áudio captado. Cortar o silêncio removeu a alucinação e acertou os tempos. Com `prompt`, o Whisper escreveu o próprio prompt no texto, inventou nomes e os tempos viraram grade de 1–2 s. FLAC no lugar de Opus: inconclusivo (uma amostra, sem gabarito do que foi dito).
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
| 01/12/2026 | Não cortar o silêncio antes de enviar; corrigir depois com a separação de vozes | Mesmo com tempo por palavra o Whisper estica a 1ª palavra sobre o silêncio (36,4–46,8 s); cortar o áudio arrisca perder fala baixa | Claude (a confirmar no Go) |

## Tarefas e provas
| # | Tarefa | Depende de | Cenário (ação → resultado) | Prova | Nível | Resultado |
|---|---|---|---|---|---|---|

## Pendências e fora de escopo
- Prompt de contexto e FLAC: reavaliar quando houver gravação com texto conhecido.
- Cortar silêncio antes do envio à Groq: idem.
- Cadastro da voz do dono no app (nenhuma voz salva hoje): ação do Renan, sem código.
- Item 4 (trecho curto herda o vizinho) ainda é inferência: reproduzir antes de planejar a correção.

## Retro
-
