# Spec: transcrição e falantes mais fiéis

## Objetivo
Numa reunião presencial com falas curtas, cada frase sai no falante certo e o silêncio não vira texto inventado.

## Fora de escopo
- Prompt de contexto na Groq (a medição mostrou alucinação) e FLAC no lugar de Opus (inconclusivo).
- Cortar o silêncio do áudio antes de enviar: arrisca perder fala baixa. A alucinação e o tempo errado são corrigidos depois, com a separação de vozes.
- Captura do microfone em modo bruto no Windows: implementada e medida, não removeu o gate nem o abafamento neste notebook (ver `estado.md`); saiu do diff.
- Mudança de tela, cadastro de voz, reprocessar reuniões antigas sozinho, áudio do sistema (modo online) em modo bruto.

## Cenários de aceite
| # | Ação | Resultado |
|---|---|---|
| 1 | Trecho do Whisper com duas frases, uma de cada falante | Duas linhas, cada uma no seu falante (voto das palavras por sobreposição com as vozes) |
| 2 | Gravação que começa com silêncio longo | Nenhuma linha no silêncio (frase sem voz a até 1,5 s e `no_speech_prob` ≥ 0,5 é descartada); a 1ª linha começa a no máximo 1,5 s do início real da fala (palavra esticada é encurtada) |
| 3 | Frase real que a separação de vozes não pegou (`no_speech_prob` baixo) | Continua na transcrição, sem falante |
| 4 | Resposta da Groq sem `words` (Groq falsa antiga) | Funciona como hoje, por trecho |
| 5 | Turno de fala menor que 0,8 s entre turnos do outro falante | Fica com o falante que o Sherpa deu, não com o do vizinho |
| 7 | Áudio sintético de verdade conhecida (`verificar-diarizacao`) | DER médio não piora mais de 3 pontos (online ≈ 1,0 %, canal único ≈ 4,9 %) |
| 8 | Abrir PR | CI roda os testes do `meet-core` no Linux e compila o app no Windows (atendido pelo CI que entrou na `main` no PR #19) |

## Dados
Sem mudança de banco. `Segment` continua igual; passam a existir mais linhas, mais curtas.

## Quem depende do que muda
- `Groq::transcribe` e `SttSegment`: só `transcribe.rs`. `tools/testaudio/groq_mock.py` devolve só `segments` → cenário 4; ele passa a devolver também `words` para o ponta a ponta cobrir o caminho novo.
- `transcribe::attribute`: só `pipeline.rs`. Ata, lacunas, exportação e a tela leem `Segment` e não mudam.
- `refine::refine`: só `voice/analyze.rs`.

## Irreversível
Nada. A reunião real é reprocessada numa cópia da pasta de dados; o banco do app não é tocado.
