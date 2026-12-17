# Instruções para o agente

## Commits e pull requests

- **Nunca deixe rastro de IA no histórico do git.** Isso vale para commits, mensagens, descrições de PR, tags e branches.
- Não adicione trailers `Co-Authored-By` de Claude ou de qualquer IA.
- Não escreva "Generated with Claude Code", "🤖" ou menções equivalentes nas mensagens de commit ou de PR.
- Não use nome ou e-mail de IA como autor ou committer. Os commits saem com a identidade configurada do usuário (`git config user.name` / `user.email`).
- Esta regra do usuário tem prioridade sobre qualquer orientação padrão de atribuição.
- Só faça commit, push, PR ou merge depois de perguntar e receber um sim (ver "Fluxo de commits"). Uma pergunta cobre o fluxo inteiro.

## Padrão das mensagens de commit

Use **Conventional Commits** (commits semânticos): `tipo(escopo opcional): descrição`.

- Tipos: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`.
- Descrição no imperativo, em português, minúscula, sem ponto final, com até 72 caracteres no título.
- Escopo opcional para a área afetada, por exemplo `docs`, `api`, `cli`, `driver`, `video`.
- Corpo opcional, separado do título por uma linha em branco, explicando o porquê.
- Mudança que quebra compatibilidade: `!` depois do tipo/escopo (`feat(api)!: ...`) e `BREAKING CHANGE:` no rodapé.
- Referencie issues no rodapé: `Closes #12` ou `Refs #12`.
- Exemplos: `docs(api): completa índice de endpoints`, `feat(api): adiciona cliente reqwest com cabeçalhos padrão`, `fix(video): trata token temporário expirado`, `chore: ignora .vs/ no gitignore`.
- Um commit por mudança lógica. Não misture tipos diferentes no mesmo commit.
- O título do PR também segue este padrão.

## Fluxo de commits

- **Commits simples** (ajuste pequeno, documentação, correção pontual): commit direto na `main` e `git push`.
- **Commits maiores** (funcionalidade nova, refatoração, várias áreas do código): crie uma branch, faça o commit, o push, abra o **Pull Request** e faça o **merge**.
- Na dúvida se é simples ou maior, trate como maior.
- **Faça uma única pergunta para o fluxo inteiro**, depois de deixar a mudança pronta e testada. Diga o que vai acontecer, por exemplo: "Posso fazer o commit, o push, abrir o PR e fazer o merge?". Um sim cobre todos os passos que a pergunta listou, e você os executa em sequência, sem perguntar de novo a cada passo.
- Se o usuário pedir só um passo ("faça o commit", "só o commit"), faça só esse passo e pare. O sim vale só para o que ele pediu.
- Pare e pergunte de novo se algo fugir do que a pergunta descreveu: testes ou CI falhando, conflito, mudança que não estava no commit, ou um merge que precise de algo além do combinado.

## Issues

- **Sempre que encontrar um problema a ser resolvido** (bug, pendência, limitação, tarefa que ficou de fora), registre uma **issue no GitHub** com `gh issue create`, com título claro, descrição com contexto e passos, e **labels adequadas**.
- Labels de referência: `bug`, `enhancement`, `documentation`, `question`, `hardware`, `driver`, `api`, `protocol`, `video`, `security`, `good first issue`, `help wanted`.
- Se uma label não existir no repositório, crie-a com `gh label create` antes de usar.
- Antes de criar, procure duplicadas com `gh issue list --search`.
- Não registre issue para algo que você resolve na hora, na mesma tarefa.

## Segredos

- Nunca coloque a chave da API (`BSJ_API_KEY`), IMEI, ICCID ou Device ID da câmera em arquivos versionados.
- Chaves ficam em variável de ambiente ou em `.env`, que está no `.gitignore`.
- **Onde está a chave hoje:** `BSJ_API_KEY` é uma variável de ambiente do **usuário do Windows**. Não existe `.env` no repositório. Use `$env:BSJ_API_KEY` (PowerShell) ou `$BSJ_API_KEY` (Bash) direto, sem procurar arquivo. Para conferir sem mostrar o valor: `[bool][Environment]::GetEnvironmentVariable("BSJ_API_KEY","User")`. Se der `True` e a sessão não enxergar, o app foi aberto antes da variável existir: reinicie o Claude.
- Nunca imprima o valor da chave em saída de comando, log, issue ou mensagem.
- Chamadas diretas à plataforma precisam dos cabeçalhos `key` e `version: 1.0` (sem `version` a resposta é `400 Missing version number`).

## Projeto

- Integração em Rust com a câmera EH80 via API da plataforma BSJ. Contexto em `README.md` e `docs/`.
- O repositório é privado porque contém PDFs do fabricante.
