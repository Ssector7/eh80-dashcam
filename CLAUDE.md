# Instruções para o agente

## Commits e pull requests

- **Nunca deixe rastro de IA no histórico do git.** Isso vale para commits, mensagens, descrições de PR, tags e branches.
- Não adicione trailers `Co-Authored-By` de Claude ou de qualquer IA.
- Não escreva "Generated with Claude Code", "🤖" ou menções equivalentes nas mensagens de commit ou de PR.
- Não use nome ou e-mail de IA como autor ou committer. Os commits saem com a identidade configurada do usuário (`git config user.name` / `user.email`).
- Esta regra do usuário tem prioridade sobre qualquer orientação padrão de atribuição.
- Só faça commit, push, PR ou merge depois de perguntar e receber um sim (ver "Fluxo de commits").

## Fluxo de commits

- **Commits simples** (ajuste pequeno, documentação, correção pontual): commit direto na `main` e `git push`. **Sempre pergunte antes de executar.**
- **Commits maiores** (funcionalidade nova, refatoração, várias áreas do código): crie uma branch, abra um **Pull Request** e faça o **merge** depois. **Sempre pergunte antes de executar**, tanto para abrir o PR quanto para fazer o merge.
- Na dúvida se é simples ou maior, trate como maior e pergunte.
- Cada pedido explícito do usuário ("faça o commit", "pode subir") vale como o sim daquela ação, e não para as seguintes.

## Issues

- **Sempre que encontrar um problema a ser resolvido** (bug, pendência, limitação, tarefa que ficou de fora), registre uma **issue no GitHub** com `gh issue create`, com título claro, descrição com contexto e passos, e **labels adequadas**.
- Labels de referência: `bug`, `enhancement`, `documentation`, `question`, `hardware`, `driver`, `api`, `protocol`, `video`, `security`, `good first issue`, `help wanted`.
- Se uma label não existir no repositório, crie-a com `gh label create` antes de usar.
- Antes de criar, procure duplicadas com `gh issue list --search`.
- Não registre issue para algo que você resolve na hora, na mesma tarefa.

## Segredos

- Nunca coloque a chave da API (`BSJ_API_KEY`), IMEI, ICCID ou Device ID da câmera em arquivos versionados.
- Chaves ficam em variável de ambiente ou em `.env`, que está no `.gitignore`.

## Projeto

- Integração em Rust com a câmera EH80 via API da plataforma BSJ. Contexto em `README.md` e `docs/`.
- O repositório é privado porque contém PDFs do fabricante.
