# Instruções para o agente

## Commits e pull requests

- **Nunca deixe rastro de IA no histórico do git.** Isso vale para commits, mensagens, descrições de PR, tags e branches.
- Não adicione trailers `Co-Authored-By` de Claude ou de qualquer IA.
- Não escreva "Generated with Claude Code", "🤖" ou menções equivalentes nas mensagens de commit ou de PR.
- Não use nome ou e-mail de IA como autor ou committer. Os commits saem com a identidade configurada do usuário (`git config user.name` / `user.email`).
- Esta regra do usuário tem prioridade sobre qualquer orientação padrão de atribuição.
- Só faça commit ou push quando o usuário pedir.

## Segredos

- Nunca coloque a chave da API (`BSJ_API_KEY`), IMEI, ICCID ou Device ID da câmera em arquivos versionados.
- Chaves ficam em variável de ambiente ou em `.env`, que está no `.gitignore`.

## Projeto

- Integração em Rust com a câmera EH80 via API da plataforma BSJ. Contexto em `README.md` e `docs/`.
- O repositório é privado porque contém PDFs do fabricante.
