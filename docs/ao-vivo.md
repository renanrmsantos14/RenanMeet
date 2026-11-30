# Modo ao vivo: legenda, falantes e tradução durante a chamada

> Documento de desenho, sem código de produção. O protótipo de interface está em
> `crates/meet-app/examples/legenda.rs` (dados simulados) e os prints em `docs/features/ao-vivo/prints/`.
> Preços pesquisados em 30/11/2026 nas páginas dos fornecedores e em comparadores; eles mudam, então confira antes de contratar.

> **Situação: adiado (30/11/2026, decisão do Renan).** O uso real é a ata depois da reunião; o ao vivo não resolve um
> problema de hoje. Fica registrado para retomar se a legenda durante a chamada passar a importar.
>
> **Conta da cota grátis da Groq** (limites de console.groq.com/docs/rate-limits em 30/11/2026, iguais para
> `whisper-large-v3` e `-turbo`: 20 envios/min, 2.000/dia, 7.200 s de áudio/h, 28.800 s/dia, mínimo de 10 s cobrado por envio).
> Estimativa com ~600 falas de ~6 s por hora:
>
> | Modo | Envios/h | Áudio contado/h | Cabe por dia |
> |---|---|---|---|
> | Ao vivo, uma fala por envio | ~600 | 3.600 a 6.000 s | ~3 h (trava no limite de envios/dia) |
> | Ao vivo, trechos de 5 a 15 s cortados no silêncio | até 720 | até 7.200 s | ~2,7 h |
> | Só no fim, blocos de 10 min (`CHUNK_SECS`) | 6 | 3.600 s | ~8 h |
>
> - No plano grátis o ao vivo **não custa dinheiro**; gasta mais cota (até ~1,7× os segundos e ~100× os envios).
> - A legenda sai por frase, de 1 a 15 s depois da fala; não é palavra por palavra.
> - Se voltar: a ata tem que reaproveitar o texto do ao vivo, senão a reunião é transcrita duas vezes e estoura o limite por hora.
>   O Parakeet local (sem cota, menor atraso) é a alternativa a medir primeiro.

## Resumo

- **O que muda**: hoje o RenanMeet grava e só depois transcreve, separa as vozes e gera a ata. O modo ao vivo põe uma
  **legenda flutuante** por cima da chamada, com o **nome de quem fala** e, se quiser, a **tradução**.
- **O que não muda**: a gravação em disco e o processamento depois da reunião continuam iguais e continuam sendo a
  versão oficial (ata, transcrição revisada, falantes). O ao vivo é um rascunho rápido; a ata é a versão boa.
- **Recomendação**: começar com o que já temos: cortar o áudio em falas (VAD) e mandar cada fala para o Whisper da
  Groq (~US$ 0,07 por hora de reunião, texto ~1 s depois que a pessoa para de falar). Falantes pelo mesmo modelo de voz
  que o app já usa (CAM++), comparando cada fala com as vozes salvas. Tradução só da frase fechada, pelo LLM da Groq.
  Só partir para um serviço com texto "palavra por palavra" (Soniox ou Deepgram) se a espera de ~1 s incomodar.

## 1. Como o app funciona hoje (o ponto de partida)

| Etapa | Onde está | O que faz |
|---|---|---|
| Captura | `audio/capture.rs` | Linux: `parec` em subprocesso; Windows: WASAPI (`cpal`). Entrega quadros de **20 ms, mono, 48 kHz**. |
| Gravação | `audio/recorder.rs` | Junta microfone (canal esquerdo) e áudio do sistema (direito) e grava Ogg Opus direto no disco. Nada fica na memória. |
| Transcrição | `transcribe.rs`, `groq.rs` | Depois de parar: blocos de até 10 min para o `whisper-large-v3` da Groq. |
| Falantes | `voice/*` | Depois de parar: segmentação pyannote (Sherpa, subprocesso) + impressão de voz CAM++ + agrupamento da gravação inteira + comparação com as vozes salvas (cosseno ≥ 0,5). |
| Ata | `minutes.rs` | LLM da Groq (`openai/gpt-oss-120b`). |

O ponto importante: a separação de vozes atual **precisa da gravação inteira** (ela agrupa todas as falas de uma vez).
Ao vivo não temos o futuro, então essa parte tem que ser refeita de forma incremental (seção 4).

## 2. Visão geral do ao vivo

```mermaid
flowchart LR
  A[Quadros 20 ms<br/>mic + sistema] --> R[Gravador<br/>Opus em disco]
  A -- cópia, nunca bloqueia --> V[VAD<br/>corta em falas]
  V --> T[Transcrição<br/>da fala]
  V --> E[Impressão de voz<br/>CAM++]
  E --> F[Quem é?<br/>vozes salvas + falantes da reunião]
  T --> J[Junta texto + falante]
  F --> J
  J --> L[Legenda na tela]
  J --> X[Tradução<br/>só frase fechada] --> L
  R -. depois de parar .-> P[Processamento atual<br/>ata oficial]
```

Regras de desenho:

1. **A gravação manda.** O ao vivo recebe uma *cópia* dos quadros por um canal com limite (`sync_channel` + `try_send`,
   o mesmo padrão do `parec-reader`). Se o ao vivo atrasar, ele perde quadros; a gravação nunca espera.
2. **Uma thread só para o ao vivo**, fora da thread da interface (a mesma regra do PR #7: nada pesado na UI).
3. **Tudo desligável.** Sem o modo ao vivo ligado, o app continua com os mesmos ~27 MB parado.

## 3. Captura de áudio para o ao vivo

O áudio já chega pronto no `Recorder::run`: um quadro do microfone e um do sistema a cada 20 ms. Falta:

- **Copiar os quadros** para a thread do ao vivo (o "tee" do diagrama), mantendo os dois canais separados.
- **Reamostrar 48 kHz → 16 kHz** (o Whisper e o CAM++ usam 16 kHz). Já existe `audio/resample.rs`.
- **VAD (detector de voz)**: decide onde começa e termina cada fala. Sem ele mandaríamos silêncio para a nuvem (custo)
  e o Whisper inventa frases em silêncio (as "alucinações" que o app já filtra). Opção: Silero VAD pelo próprio Sherpa-ONNX,
  que o app já baixa. Regra inicial: fala termina depois de 0,5 s de silêncio; fala com mais de 15 s é cortada no ponto mais
  quieto (como o `chunk_ranges` já faz com blocos de 10 min).

**Vantagem do modo online**: os canais vêm separados. O microfone é você; o áudio do sistema são os outros.
Isso resolve metade da identificação de graça (seção 4).

**Cuidado com eco**: sem fone de ouvido, o microfone também capta a voz dos outros saindo da caixa de som, e a frase
aparece duas vezes. Primeira versão: recomendar fone e, quando os dois canais tiverem a mesma fala ao mesmo tempo, ficar só
com o do sistema. Depois: cancelamento de eco (o do WebRTC tem versão em Rust).

## 4. Transcrição em streaming

### Conceitos rápidos

- **Parcial**: texto provisório que aparece enquanto a pessoa ainda fala e pode mudar ("vamos começar" → "vamos começar pela agenda").
- **Final**: texto fechado de uma fala, que não muda mais.
- **Endpointing**: o momento em que o sistema decide que a fala acabou.
- **Latência**: tempo entre a pessoa falar e o texto aparecer. Para legenda, abaixo de ~1 s parece "ao vivo"; 2–3 s ainda dá
  para acompanhar; mais que isso atrapalha.
- **RTF** (fator de tempo real): tempo de processamento ÷ duração do áudio. RTF 0,2 = 10 s de áudio em 2 s.

### Opções

| Opção | Tipo | Parcial palavra a palavra | Português | Custo por hora de áudio | Latência típica | Observação |
|---|---|---|---|---|---|---|
| **Groq Whisper por fala** (`whisper-large-v3-turbo`) | nuvem, por requisição | não (só final) | sim | US$ 0,04/h de tabela; com o mínimo de 10 s por requisição, ~US$ 0,07/h numa reunião com ~600 falas curtas (estimativa) | fim da fala + ~0,5–1 s (estimativa, não medido) | Já temos cliente, chave e testes. A mesma Groq faz a ata. |
| **Soniox** | nuvem, WebSocket | sim | sim | US$ 0,12/h com separação de falantes e detecção de idioma inclusas; tradução no mesmo fluxo, cobrada por token (~US$ 0,18/h numa página deles; conferir) | ~0,3–0,5 s (do fornecedor) | O mais completo para este caso: texto, falante e tradução num só fluxo. |
| **Deepgram Nova-3 Multilingual** | nuvem, WebSocket | sim | sim | US$ 0,0058/min (≈ 0,35/h) em promoção ou US$ 0,0092/min (≈ 0,55/h) de tabela; separação de falantes +US$ 0,12/h | ~0,3 s (do fornecedor) | Preço muda entre fontes; conferir na página. |
| **AssemblyAI Universal-Streaming Multilingual** | nuvem, WebSocket | sim | sim (EN, ES, FR, DE, IT, PT) | US$ 0,15/h, **cobrado pelo tempo de conexão aberta**, não pelo áudio | ~0,3–0,5 s (do fornecedor) | Fechar a conexão em pausas longas, senão paga silêncio. |
| **OpenAI GPT-Realtime-Whisper / Live-Transcribe** | nuvem, WebSocket | sim | sim | US$ 0,017/min ≈ US$ 1,02/h | baixa (do fornecedor) | Caro para reunião longa. `GPT-Realtime-Translate` (fala → tradução) sai US$ 0,034/min ≈ US$ 2,04/h. |
| **Azure Speech** | nuvem | sim | sim | não confirmei o valor (a página não mostrou o preço); 5 h/mês grátis | baixa | Tradução em tempo real cobre até 2 idiomas por hora de áudio. |
| **Parakeet TDT 0.6B v3** (NVIDIA) pelo Sherpa-ONNX | local, por fala | não | sim, mas treinado em **português europeu** | zero (CPU do computador) | fim da fala + ~0,3–1 s em CPU boa (palpite, medir) | Melhor aposta local: modelo de ~600 M parâmetros, roda no Sherpa que já usamos. |
| **whisper.cpp com janela deslizante** (LocalAgreement) | local | sim (com atraso) | sim | zero | ~3 s no artigo original (em GPU) | Volta o modelo pesado que o RenanMeet tirou de propósito (D1): ~1–2 GB de RAM e CPU alta durante a chamada. |
| **Sherpa-ONNX Zipformer streaming** | local, streaming de verdade | sim | **não achei modelo em português** | zero | < 0,5 s | Só serve se aparecer (ou treinarmos) um modelo pt-BR. |

Notas honestas: as latências da nuvem são o que os fornecedores divulgam; nenhuma foi medida aqui. Os preços são de páginas
oficiais e comparadores de terceiros, com divergência em Deepgram e na tradução da Soniox.

### Por que começar pela Groq por fala

1. **Custo**: centavos por reunião, contra US$ 0,12 a 2 por hora nos outros.
2. **Código**: o cliente HTTP (`groq.rs`), a chave no cofre, o filtro de alucinações e o servidor falso de testes já existem.
3. **Privacidade igual à de hoje**: o mesmo fornecedor que já recebe o áudio depois da reunião.
4. **Limite**: não há parcial. O texto aparece inteiro ~1 s depois que a pessoa para de falar. Numa fala longa (15 s) a
   legenda fica 15 s parada. Mitigação: cortar falas longas em pedaços de ~5 s.
5. **Conferir antes**: o limite de requisições por minuto da conta Groq (uma reunião animada pode passar de 20 falas por minuto).

Se a espera incomodar, a próxima opção é a **Soniox** (texto palavra a palavra, falantes e tradução no mesmo fluxo).
A interface do protótipo já trata parcial e final, então trocar o motor não muda a tela.

## 5. Quem está falando, ao vivo

Hoje (depois da reunião): o Sherpa acha os trechos de fala da gravação inteira, o CAM++ gera uma "impressão de voz"
(um vetor de 192 números) por trecho e um agrupamento junta os trechos parecidos. Ao vivo fazemos o mesmo, **uma fala por vez**:

1. Fala fechada pelo VAD (com pelo menos ~1 s de áudio) → impressão de voz com o `Extractor` que já existe (`voice/embedding.rs`).
2. Compara com **as vozes salvas** (`VoiceStore::identify`, mesmo limiar 0,5). Bateu → mostra o nome.
3. Não bateu → compara com **os falantes já vistos nesta reunião** (a média das impressões de cada um, `weighted_mean`).
   Parecido o bastante (a mesma régua de distância do `refine.rs`, 0,75) → é a mesma pessoa; atualiza a média.
4. Nada parecido → novo "Falante N".

Na tela:

- **Rótulo provisório**: até juntar ~2 s de fala, o nome aparece como "Falante 1?" (itálico, com contorno no chip). Com fala
  suficiente, vira o nome salvo ou fica "Falante N".
- **Correção para trás**: quando "Falante 1?" vira "Renan", as linhas anteriores daquela voz também mudam. O protótipo faz isso.
- **Cor fixa por falante**, a mesma paleta do app (`PALETTE` em `main.rs`), para o olho seguir a conversa sem ler o nome.

Atalhos e limites:

- **Modo online**: o canal do microfone é sempre o dono do computador (a voz marcada como "dono" nas vozes salvas). Só o canal
  do sistema precisa de identificação.
- **Modo presencial** (um microfone para a sala): mais difícil. O DER de 4,9 % medido hoje é do processamento completo;
  ao vivo vai errar mais (palpite: sem o agrupamento global, vozes parecidas se confundem no começo da reunião).
- **Fala sobreposta**: ao vivo, cada fala recebe um falante só. O processamento depois da reunião continua corrigindo.
- **Serviços com separação de falantes** (Soniox, Deepgram) devolvem "falante 0, 1, 2", sem nome. O nome continua vindo das
  vozes salvas locais: juntamos o rótulo deles com a nossa impressão de voz.
- **Custo de CPU**: o CAM++ é pequeno e já roda neste app; o custo por fala deve ser baixo (palpite, medir na etapa 2).

## 6. Tradução simultânea (opcional)

- **Só traduz frase fechada.** Traduzir o parcial faz o texto "piscar" e custa várias vezes mais. Enquanto a tradução não chega,
  a legenda mostra o original esmaecido e em itálico; quando chega, troca (protótipo: 0,7 s depois).
- **Seletor de idioma** na própria legenda: Original, Inglês, Espanhol (dá para crescer para uma lista). Opção "com original"
  mostra o texto falado em letra menor embaixo da tradução.
- **Motor**:
  - *LLM da Groq*: já usamos para a ata. Uma reunião de 1 h tem ~9 mil palavras; mesmo mandando as 2 frases anteriores como
    contexto, dá centavos por hora (estimativa; conferir o preço do modelo escolhido). Latência ~0,3–1 s (estimativa).
    O prompt leva um glossário (nomes de pessoas, clientes, termos da empresa) e trata a fala como dado, não como instrução
    (o mesmo cuidado anti-injeção da ata).
  - *Soniox*: traduz no mesmo fluxo da transcrição.
  - *OpenAI GPT-Realtime-Translate*: fala → tradução direto, US$ 2,04/h.
  - *Local* (Opus-MT/Marian ou NLLB pequeno): sem internet, qualidade menor (palpite, não testado).
- **Idioma da fala**: começa fixo em português (como hoje, `language: "pt"`). Reunião com gente falando inglês pede detecção
  de idioma por fala (o Whisper e a Soniox fazem).

## 7. A legenda por cima das outras janelas

O protótipo é uma janela Slint própria, separada da janela principal:

- `no-frame: true` (sem barra de título), `always-on-top: true` (fica por cima do Meet/Teams/Zoom), fundo translúcido.
- Arrasta por qualquer ponto vazio; botões de tamanho da letra (A− / A+) e fechar (✕).
- Mostra as 3 últimas frases, a mais nova embaixo e mais forte; as antigas sobem e esmaecem.

O que falta para virar produto, por sistema:

| Sistema | Sempre no topo | Posição | Transparência | Problema |
|---|---|---|---|---|
| Windows | funciona (janela "topmost") | funciona | funciona | Aparece no **compartilhamento de tela**. Dá para esconder da captura com `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` (Windows 10 2004+). |
| Linux X11 | funciona | funciona | precisa de compositor | Sem compositor os cantos ficam pretos (é o caso do Xvfb dos prints). |
| Linux Wayland (GNOME) | **não garantido** | **o app não pode se posicionar** | funciona | O Wayland não deixa app escolher a posição nem ficar por cima. Saída provável: abrir a legenda pelo XWayland (palpite, testar no Ubuntu do Renan). KDE e Sway têm "layer-shell", o GNOME não. |

Outros pontos:

- **Clique atravessando** (a legenda não rouba o clique da chamada): opcional, via `winit` (`set_cursor_hittest`). Fica para a etapa 4.
- **Lembrar a posição e o tamanho** entre reuniões.
- **Acessibilidade**: letra de 16 a 34 px, contraste alto (branco sobre quase preto), no máximo 3 frases.

## 8. Riscos

| Risco | Impacto | Como tratar |
|---|---|---|
| Áudio sai do computador o tempo todo durante a reunião | LGPD e confiança dos participantes | O lembrete LGPD que já existe ganha a frase "legenda ao vivo usa serviço na nuvem". Ao vivo desligado por padrão. Opção local (Parakeet) para reuniões sensíveis. |
| Legenda aparece no compartilhamento de tela | expõe a transcrição para todos | Windows: excluir da captura. Linux: avisar ao compartilhar a tela inteira. |
| Custo sem controle | conta cara | Mandar só fala (VAD), nunca silêncio. Em serviços cobrados por conexão aberta (AssemblyAI), fechar nas pausas. Mostrar o custo estimado da reunião nos Ajustes. |
| CPU e RAM durante a chamada | a chamada trava; o app promete "pesado só depois" | Na nuvem, o local fica só com VAD + CAM++. Modelo local de transcrição só como opção. Medir RAM e CPU na etapa 1 (meta: < 150 MB e < 10 % de CPU com nuvem; estimativa a confirmar). |
| Eco sem fone | frase duplicada, falante errado | Recomendar fone; depois, cancelamento de eco. |
| Ao vivo erra mais que a ata | gente confia no rascunho | O ao vivo é rascunho; a ata oficial continua sendo feita depois, com o processamento completo. |
| Whisper inventa frase em silêncio ou ruído | legenda com lixo | VAD + o filtro de repetição que já existe. |
| Wayland | legenda sem ficar por cima | XWayland; documentar. |
| Rede lenta ou fora | legenda some | Mostrar "sem conexão" na legenda; a gravação continua. |
| Windows sem prova | nada do Windows foi compilado aqui (falta MSVC) | Provar no notebook Windows antes de liberar. |

## 9. Plano em etapas

Cada etapa termina com prova na mesma superfície que a pessoa usa, como no resto do projeto.

| Etapa | Entrega | Prova |
|---|---|---|
| **0. Protótipo de interface** (este PR) | Janela de legenda com seletor de idioma, cores por falante, nome provisório e tradução simulada. | Prints e GIF; 4 testes da lógica de exibição (`cargo test -p meet-app --example legenda`). |
| **1. Legenda original pela Groq** | Cópia dos quadros do gravador, reamostragem, VAD, envio de cada fala ao Whisper, legenda real. Canal do microfone com o nome do dono. | Áudio sintético (`tools/testaudio`) tocando no monitor + Groq falsa: latência fim-da-fala → texto, RAM e CPU durante a gravação, gravação intacta. Depois um teste curto com a Groq de verdade. |
| **2. Falantes ao vivo** | Impressão de voz por fala, vozes salvas, falantes da reunião, nome provisório e correção para trás. | Nos 8 áudios sintéticos: acerto do nome ao vivo comparado com o do processamento completo. |
| **3. Tradução** | Tradução da frase fechada pelo LLM da Groq, seletor e "com original". | Latência da tradução e custo por hora medidos; revisão de 20 frases traduzidas. |
| **4. Sobreposição de verdade** | Posição salva, clique atravessando, excluir da captura no Windows, teste no Wayland. | Prints no Linux (X11 e Wayland) e no Windows, com Meet aberto atrás. |
| **5. Decidir o motor** | Comparar Groq por fala, Soniox e Parakeet local com o mesmo áudio. | Tabela de latência, erro de palavras e custo; decisão registrada em `docs/decisoes.md`. |

Decisões que ficam para o Renan (não bloqueiam a etapa 1):

1. Aceita o áudio indo para a nuvem durante a reunião, ou o ao vivo precisa ser local desde o início?
2. Qual idioma de tradução importa de verdade (inglês, espanhol, outro)?
3. Vale pagar ~US$ 0,12–0,55 por hora por texto palavra a palavra, ou ~1 s de espera está bom?

## Como rodar o protótipo

```bash
cargo run -p meet-app --example legenda                       # original em português
cargo run -p meet-app --example legenda -- --idioma en        # tradução para inglês, com o original embaixo
cargo run -p meet-app --example legenda -- --idioma es --sem-original
cargo run -p meet-app --example legenda -- --pular 12 --opaco # começa no segundo 12; sem transparência
cargo test  -p meet-app --example legenda                     # lógica de exibição
```

Os dados são simulados: 7 falas de 3 pessoas (Renan e Ana com voz salva; o terceiro sem voz salva fica "Falante 3"),
no ritmo de ~2,6 palavras por segundo, frase fechando 0,35 s depois da última palavra e tradução 0,7 s depois disso.

## Fontes dos preços

- Groq: [whisper-large-v3-turbo](https://console.groq.com/docs/model/whisper-large-v3-turbo), [preços](https://groq.com/pricing)
- Soniox: [preços](https://soniox.com/pricing), [comparação](https://soniox.com/compare/stt/pricing)
- Deepgram: [preços](https://deepgram.com/pricing)
- AssemblyAI: [preços](https://www.assemblyai.com/pricing.md), [streaming multilíngue](https://assemblyai.com/blog/introducing-multilingual-universal-streaming)
- OpenAI: [GPT-Realtime-Whisper](https://developers.openai.com/api/docs/models/gpt-realtime-whisper), [GPT-Realtime-Translate](https://developers.openai.com/api/docs/models/gpt-realtime-translate)
- Azure: [Speech](https://azure.microsoft.com/en-us/pricing/details/cognitive-services/speech-services/)
- Parakeet TDT v3: [modelo no Sherpa-ONNX](https://csukuangfj.github.io/sherpa/onnx/pretrained_models/offline-transducer/nemo-transducer-models.html), [cartão do modelo](https://build.nvidia.com/nvidia/parakeet-tdt-0_6b/modelcard)
- Whisper streaming: [ufal/whisper_streaming](https://github.com/ufal/whisper_streaming), [artigo](https://arxiv.org/abs/2307.14743)
