# Estado: modo ao vivo (legenda, falantes, tradução)

- **Nível**: 2 (feature grande), por enquanto só desenho.
- **Etapa**: 0 de 5 (protótipo de interface) concluída em 30/11/2026, PR em rascunho. Desenho completo em `docs/ao-vivo.md`.
- **Próximo passo**: o Renan responder às 3 decisões do fim de `docs/ao-vivo.md` (nuvem ou local, idioma da tradução, pagar por parcial);
  depois, etapa 1 (legenda original pela Groq, por fala).

## Decisões tomadas sem o Renan (rever)
1. Protótipo em Slint como `example` do `meet-app` (mesma pilha do app; não entra no executável publicado).
2. Dados simulados (7 falas, 3 pessoas), sem áudio, rede ou modelo.
3. Motor recomendado para começar: Groq Whisper por fala (VAD); tradução só de frase fechada.

## Provas
- `cargo test -p meet-app --example legenda`: 4 testes passando.
- Prints e GIF no Xvfb em `prints/` (com `--opaco`, porque o Xvfb não tem compositor). O clique no "EN" do GIF é um clique real (`xdotool`).
- Não provado: transparência num desktop com compositor, Wayland, Windows.
