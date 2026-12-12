# Servidor HTTP

API pública para o app mobile e a web. Fica entre o app e a plataforma BSJ: guarda a chave da plataforma, faz login próprio e controla quem vê qual câmera. É genérico em `CameraProvider`, então na fase 2 a plataforma pode ser trocada por um servidor JT808/JT1078 próprio.

## Configuração (variáveis de ambiente)

| Variável | Obrigatória | Padrão | Função |
|---|---|---|---|
| `BSJ_API_KEY` | sim (para `serve`) | | Chave da API da plataforma. Nunca vai para o repositório nem para o app |
| `JWT_SECRET` | sim (para `serve`) | | Segredo que assina os tokens. Mínimo de 32 caracteres |
| `BIND_ADDR` | não | `127.0.0.1:3000` | Endereço e porta do servidor |
| `DATABASE_URL` | não | `sqlite://eh80.db` | Banco SQLite |
| `JWT_TTL_SECS` | não | `3600` | Validade do token de login |
| `BSJ_BASE_URL` | não | `https://y.gpstracktech.com/api` | Troca o endereço da plataforma (testes) |
| `EH80_PASSWORD` | não | | Senha para `create-user`. Se faltar, o programa pergunta |

## Comandos

```powershell
cargo run -- create-user rafa          # cria usuário (senha com 12+ caracteres)
cargo run -- grant rafa 01234567890    # dá acesso à câmera (ID com letras e números)
cargo run -- serve                     # sobe o servidor (também é o padrão)
```

A senha nunca vai na linha de comando, para não ficar no histórico do shell.

## Endpoints

Tudo em `/api/v1`, menos o login, exige `Authorization: Bearer <token>`. Erros têm sempre o formato `{ "error": { "code": "...", "message": "..." } }`.

| Método | Caminho | Função |
|---|---|---|
| GET | `/health` | Saúde do servidor (sem login) |
| POST | `/api/v1/auth/login` | `{ "username", "password" }` devolve `{ "token", "token_type", "expires_in" }` |
| GET | `/api/v1/devices` | Estado das câmeras do usuário |
| GET | `/api/v1/devices/{id}` | Estado de uma câmera |
| POST | `/api/v1/devices/{id}/commands` | Envia comando. Devolve 202 e `{ "command_id" }` |
| GET | `/api/v1/commands/{id}` | Resultado: `pending`, `succeeded` ou `failed` |
| GET | `/api/v1/devices/{id}/video` | Token temporário de vídeo (5 minutos) |

### Comandos

```json
{ "command": "wake" }
{ "command": "snapshot", "channel": 1, "resolution": 1 }
```

`channel` vai de 0 a 16 (padrão 1) e `resolution` de 1 a 8 (padrão 1). Para vídeo com a câmera dormindo (AOV), envie `wake` antes.

## Escopo

O servidor só **lê dados da câmera e a acessa** (estado, comandos, resultado de comandos e vídeo). Ele **não tem rotas HTTP para cadastrar usuários, câmeras ou veículos**: isso fica na camada da aplicação original. Cadastro na plataforma BSJ (`addVehicle` e afins) também não é exposto.

Os comandos `create-user` e `grant` existem só como ferramenta local de administração, para desenvolvimento e testes. Como a identidade e as permissões vão passar a vir da aplicação original, o login próprio deste servidor é provisório (ver a issue sobre integração de autenticação).

## Segurança

- **Controle de acesso por câmera.** Câmera de outro usuário responde **404**, como se não existisse, para não revelar quais IDs existem. Só quem enviou um comando consulta o resultado.
- **Login.** Senhas com Argon2id e sal aleatório. Usuário inexistente e senha errada dão a mesma resposta, no mesmo tempo aproximado.
- **IDs de câmera** só aceitam letras e números, porque a plataforma recebe listas separadas por vírgula. Um ID com vírgula consultaria outras câmeras.
- **Erros da plataforma** (chave inválida, limite) viram mensagens genéricas para o cliente. Os detalhes ficam só no log, e a chave nunca é registrada.
- **Token de vídeo.** É do tipo "da conta" na plataforma. O servidor só o entrega para quem tem acesso à câmera pedida.

## Limitações conhecidas

- Sem limite de tentativas de login, sem CORS e sem HTTPS próprio. Em produção, use um proxy reverso com HTTPS.
- Tokens de login não podem ser revogados antes de expirar.
- **Validado contra a plataforma real** (2026-12-12) só nas rotas de leitura: `GET /devices` e `GET /devices/{id}` devolveram a câmera cadastrada. Comandos (`wake`, `snapshot`) e o token de vídeo ainda não foram testados com a câmera, que está offline sem chip.
- O campo `fix` aparece como `"unknown"` para `posState = 5` (issue #10).
