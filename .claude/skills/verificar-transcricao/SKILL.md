---
name: verificar-transcricao
description: Use ao mexer em crates/meet-core (groq, transcribe, minutes, pipeline, db, export, models, secrets) — prova com testes unitários e o ponta a ponta com a Groq falsa (sem rede, sem chave) mais o Sherpa real.
---

# Verificar transcrição, ata e pipeline (RenanMeet)

## Passos
1. `cargo test -p meet-core` (Groq com servidor local: User-Agent, Authorization, multipart, 429 com `Retry-After`, 401/404; chunking; ata map-reduce; FTS5; exportação; download com hash).
2. `cargo build --release -p meet-core --bin meetcli` e `tools/testaudio/e2e.sh` (precisa de `.cache/models` e `testdata/out/online_2.wav`, ver `verificar-diarizacao`). Ele prova: importar → processar → cada frase no falante certo → ata → nomear e guardar voz → nota na wiki chegando ao remoto → 2ª reunião reconhecendo Renan e Ana → busca. Referência: ~24 s para 197 s de áudio, pico ~375 MB (o processo sai ao terminar).
3. "Ficou no ar" (lacunas): `cargo test -p meet-core gaps` cobre leitura de valores/datas, disputa entre falantes, ordinais e "bom dia" que não são data, tarefa sem dono e lacuna da IA conferida.
   Ponta a ponta sem áudio real: `RENANMEET_DATA_DIR=<pasta> cargo run --release -p meet-core --example seed_lacunas`, Groq falsa com
   `GROQ_MOCK_ATA=$PWD/tools/testaudio/fixtures/ata_lacunas.json python3 -I tools/testaudio/groq_mock.py <verdade.json> 18731` e
   `RENANMEET_GROQ_BASE=http://127.0.0.1:18731 RENANMEET_GROQ_KEY=x meetcli minutes demo-lacunas`. Esperado no `meetcli export demo-lacunas`:
   "## Ficou no ar" com 4 itens ([00:25] Valor R$ 450 ou R$ 480?, [01:10] Data Sexta ou segunda?, [01:40] Sem responsável, [02:30] Vago);
   a lacuna inventada da fixture ("R$ 500 por van") não aparece. Ata antiga só ganha a seção ao reprocessar.
4. Falante por frase (`transcribe::attribute`, `groq::parse_segments`): `cargo test -p meet-core transcribe groq` cobre frases curtas de duas pessoas no mesmo trecho, silêncio com `no_speech_prob` alto descartado, 1ª palavra esticada sobre o silêncio, frase completa sem voz em linha própria e resposta sem `words` (Groq antiga). A Groq falsa devolve `words` (≤ 0,3 s cada), então o `e2e.sh` passa pelo caminho novo.
5. Reunião real (Windows, só com a chave salva no app): copie a pasta de dados (`%APPDATA%\RenanMeet` → scratchpad), aponte `RENANMEET_DATA_DIR` (e `RENANMEET_MODELS_DIR` para os modelos do app, `RENANMEET_WIKI_DIR` para uma pasta falsa) e rode `meetcli process <id>`; leia as linhas da tabela `segment` da cópia em modo só leitura. Nunca no banco do app; áudio e texto real não entram no repo. Compare com um gabarito (tom de voz por trecho) quando houver.
6. Chave: `meetcli key check` com a real só quando o Renan tiver cadastrado (`echo "$CHAVE" | meetcli key set`, lida da entrada padrão, nunca em argumento). Sem chave real, diga "Groq real não provada".

## Critérios
- A chave nunca aparece em log, erro ou argumento (`secrets::mask` mostra só o fim).
- Falha na ata mantém a transcrição (`Done` com `error`); falha antes de salvar deixa `Failed` com o áudio preservado.
- A nota da wiki leva só decisões e tarefas, nunca a transcrição.

## Armadilhas
- O Whisper estica a 1ª palavra sobre o silêncio (ex.: "Boa" de 36 s a 46 s) e inventa "Obrigado." no silêncio: por isso o voto usa só o último 1,0 s da palavra e descarta linha sem voz com `no_speech_prob` ≥ 0,5.
- Prompt de contexto na Groq aumentou a alucinação na medição de 01/12/2026: não use.
- A Groq responde 403 ao User-Agent de biblioteca (`Python-urllib`); o app usa `renanmeet/<versão>`.
- O modelo de ata é `openai/gpt-oss-120b` (o `llama-3.3-70b-versatile` sai em 16/08/2026).
- `RENANMEET_GROQ_BASE` redireciona a API (e2e); `RENANMEET_DATA_DIR`/`RENANMEET_WIKI_DIR`/`RENANMEET_GROQ_KEY` isolam o teste.
