# Servidor HTTP

API pública para o app mobile e a web. Fica entre o app e a plataforma BSJ: guarda a chave da plataforma e entrega só o que o usuário pode ver. É genérico em `CameraProvider`, então na fase 2 a plataforma pode ser trocada por um servidor JT808/JT1078 próprio.

## Escopo

O servidor só **lê dados da câmera e a acessa**: estado, comandos, resultado de comandos e vídeo. Ele **não cadastra nem guarda usuários, câmeras ou veículos**, e não tem rota nem comando para isso. Esse cadastro fica na aplicação original, que também é quem diz:

- **quem é o usuário**: ela emite o token JWT que o app envia a este servidor;
- **quais câmeras ele pode ver**: este servidor pergunta a ela (ver *Permissões*).

O único dado que o servidor guarda é quem enviou cada comando, para que só essa pessoa consulte o resultado.

## Configuração (variáveis de ambiente)

| Variável | Obrigatória | Padrão | Função |
|---|---|---|---|
| `BSJ_API_KEY` | sim | | Chave da API da plataforma. Nunca vai para o repositório nem para o app |
| `AUTH_JWT_KEY` ou `AUTH_JWT_KEY_FILE` | sim (um dos dois) | | Chave que valida os tokens: chave **pública** em PEM (RS256, ES256) ou segredo (HS256, mínimo de 32 caracteres). Com `_FILE`, o caminho do arquivo |
| `AUTH_JWT_ALG` | não | `RS256` | `RS256`, `ES256` ou `HS256` (não recomendado) |
| `AUTH_JWT_ISSUER` | não | | Se definido, o token precisa trazer este `iss` |
| `AUTH_JWT_AUDIENCE` | não | | Se definido, o token precisa trazer este `aud` |
| `ACCESS_API_URL` | sim | | Endereço da aplicação original para consultar permissões. Só `https` (ou `http` para localhost) |
| `ACCESS_API_KEY` | não | | Chave de serviço enviada como `Authorization: Bearer` na consulta de permissões |
| `ACCESS_CACHE_TTL_SECS` | não | `60` | Quanto tempo a lista de câmeras de um usuário fica em cache. `0` desliga |
| `BIND_ADDR` | não | `127.0.0.1:3000` | Endereço e porta do servidor |
| `DATABASE_URL` | não | `sqlite://eh80.db` | Banco SQLite |
| `BSJ_BASE_URL` | não | `https://y.gpstracktech.com/api` | Troca o endereço da plataforma (testes) |

Para subir: `cargo run` (ou `cargo run -- serve`).

## Identidade: o token da aplicação original

O app manda `Authorization: Bearer <token>`. O servidor confere a assinatura e a validade (`exp`) e usa o campo `sub` como ID do usuário. Ele **não emite tokens**.

- Só o algoritmo configurado é aceito, para impedir trocar RS256 por HS256 usando a chave pública como segredo.
- `exp` e `sub` são obrigatórios. `sub` precisa ter de 1 a 256 caracteres, sem caracteres de controle.
- Com `AUTH_JWT_ISSUER` ou `AUTH_JWT_AUDIENCE`, `iss` e `aud` passam a ser obrigatórios e conferidos.
- **O padrão é RS256 (chave pública).** Assim este servidor só consegue validar tokens, nunca emiti-los. HS256 funciona, mas os dois lados passam a guardar o mesmo segredo, e quem vazar o segredo daqui consegue forjar tokens.

## Permissões: quais câmeras o usuário vê

A cada pedido, o servidor pergunta à aplicação original quais câmeras o usuário tem (com cache de `ACCESS_CACHE_TTL_SECS`, 60 s por padrão). Uma câmera revogada deixa de aparecer em até esse tempo.

Contrato que a aplicação original precisa oferecer:

```text
GET {ACCESS_API_URL}/users/{sub}/devices
Authorization: Bearer {ACCESS_API_KEY}        (se configurada)

200 { "devices": ["id1", "id2"] }
404 usuário desconhecido: conta como sem câmeras
```

- O `sub` vai codificado na URL e não consegue abrir outro caminho.
- IDs de câmera inválidos na resposta (fora de 1 a 32 letras e números) são ignorados e registrados no log.
- Erro, timeout (5 s) ou resposta ilegível **não** viram "sem câmeras" nem entram no cache: o cliente recebe `502`.

## Endpoints

Tudo em `/api/v1` exige `Authorization: Bearer <token>`. Erros têm sempre o formato `{ "error": { "code": "...", "message": "..." } }`.

| Método | Caminho | Função |
|---|---|---|
| GET | `/health` | Saúde do servidor (sem token) |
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

## Segurança

- **Controle de acesso por câmera.** Câmera que o usuário não tem responde **404**, como se não existisse, para não revelar quais IDs existem. Só quem enviou um comando consulta o resultado.
- **Tokens.** Validados com o algoritmo fixo da configuração. Token expirado, de outra chave ou sem `sub` dá `401`.
- **Aplicação original fora do ar.** Quem já está no cache continua funcionando até o cache vencer. Quem não está recebe `502`.
- **IDs de câmera** só aceitam letras e números, porque a plataforma recebe listas separadas por vírgula. Um ID com vírgula consultaria outras câmeras.
- **Erros da plataforma e das permissões** viram mensagens genéricas para o cliente. Os detalhes ficam só no log, e nenhuma chave é registrada.
- **Token de vídeo.** É do tipo "da conta" na plataforma. O servidor só o entrega para quem tem acesso à câmera pedida.
- **Chave de serviço** (`ACCESS_API_KEY`) só trafega por `https`, exceto em `localhost`.

## Banco de dados

Uma tabela, `command_owners`, com quem enviou cada comando. Versões antigas deste servidor criavam também `users`, `user_devices` e `commands`: elas não são mais usadas nem apagadas. Para limpar, apague o arquivo do banco.

## Limitações conhecidas

- Sem limite de tentativas, sem CORS e sem HTTPS próprio. Em produção, use um proxy reverso com HTTPS (#8).
- Tokens não podem ser revogados antes de expirar. Use `exp` curto na aplicação original.
- O contrato de permissões acima é uma proposta: ajuste `src/server/access.rs` ao que a aplicação original realmente oferece.
- **Validado contra a plataforma real** (2026-12-12) só nas rotas de leitura: `GET /devices` e `GET /devices/{id}` devolveram a câmera cadastrada. Comandos (`wake`, `snapshot`) e o token de vídeo ainda não foram testados com a câmera, que está offline sem chip.
- O campo `fix` aparece como `"unknown"` para `posState = 5` (#10).
