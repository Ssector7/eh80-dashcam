# Servidor HTTP

API pública para o app mobile e a web. Fica entre o app e a plataforma BSJ: guarda a chave da plataforma e entrega só o que o usuário pode ver. É genérico em `CameraProvider`, então na fase 2 a plataforma pode ser trocada por um servidor JT808/JT1078 próprio.

## Escopo (fase 1)

Na fase 1 a **plataforma BSJ é a fonte de verdade** de usuários e câmeras, e este servidor só repassa e traduz. Ele **não guarda nada**: não tem banco de dados, não cadastra usuários, câmeras ou veículos, e não tem rota nem comando para isso. O cadastro é feito no painel da BSJ.

Quando existir o servidor JT808/JT1078 próprio (fase 2), aí sim entram banco e usuários próprios.

## Configuração (variáveis de ambiente)

| Variável | Obrigatória | Padrão | Função |
|---|---|---|---|
| `BSJ_API_KEY` | sim | | Chave da API da plataforma. Nunca vai para o repositório nem para o app |
| `AUTH_JWT_KEY` ou `AUTH_JWT_KEY_FILE` | sim (um dos dois) | | Chave que valida os tokens: chave **pública** em PEM (RS256, ES256) ou segredo (HS256, mínimo de 32 caracteres). Com `_FILE`, o caminho do arquivo |
| `AUTH_JWT_ALG` | não | `RS256` | `RS256`, `ES256` ou `HS256` (não recomendado) |
| `AUTH_JWT_PREVIOUS_KEY` ou `AUTH_JWT_PREVIOUS_KEY_FILE` | não | | Chave anterior, aceita só na validação durante a rotação (ver *Rotação da chave*) |
| `AUTH_JWT_ISSUER` | não | | Se definido, o token precisa trazer este `iss` |
| `AUTH_JWT_AUDIENCE` | não | | Se definido, o token precisa trazer este `aud` |
| `AUTH_TOKENS_NOT_BEFORE` | não | | Corte global, em RFC 3339 (`2026-12-14T15:00:00Z`): recusa todo token emitido antes (`iat`) ou sem `iat`. Não pode estar no futuro (ver *Revogação*) |
| `ACCESS_CACHE_TTL_SECS` | não | `60` | Quanto tempo a lista de câmeras de um usuário fica em cache. `0` desliga |
| `AUTH_LOGIN_ENABLED` | não | `true` | Liga `POST /api/v1/auth/login` e `POST /api/v1/auth/refresh` (ver *Login*). `false` deixa o servidor só validando tokens de outro emissor (ver *Tokens de outro emissor*) |
| `AUTH_JWT_SIGNING_KEY` ou `AUTH_JWT_SIGNING_KEY_FILE` | com o login ligado, em RS256 ou ES256 | | Chave **privada** em PEM, para assinar os tokens do login. Em HS256 vale o segredo de `AUTH_JWT_KEY` |
| `AUTH_TOKEN_TTL_SECS` | não | `3600` | Validade do token de acesso emitido, de 60 a 86400. Com o login ligado, prefira 900 (ver *Revogação*) |
| `AUTH_REFRESH_TTL_SECS` | não | `604800` (7 dias) | Validade do token de renovação, de 300 a 2592000 (30 dias), nunca menor que `AUTH_TOKEN_TTL_SECS` |
| `CORS_ALLOWED_ORIGINS` | não | | Origens da versão web, separadas por vírgula (`https://app.exemplo.com,http://localhost:5173`). Vazio desliga o CORS (ver *CORS*) |
| `ALARM_USER_LIMIT_PER_MIN` | não | `3` | Pedidos de alertas por minuto, por usuário (ver *Alertas*). `0` desliga |
| `VIDEO_SESSIONS_PER_DAY` | não | `10` | Tokens de vídeo por usuário a cada 24 h (ver *Vídeo*). `0` desliga |
| `VIDEO_MAX_SESSION_SECS` | não | `300` | Duração máxima de uma sessão de vídeo, de 30 a 3600, devolvida ao app em `max_session_secs` |
| `BIND_ADDR` | não | `127.0.0.1:3000` | Endereço e porta do servidor |
| `BSJ_BASE_URL` | não | `https://y.gpstracktech.com/api` | Troca o endereço da plataforma (testes) |
| `BSJ_DEVICE_UTC_OFFSET` | não | `-03:00` | Fuso configurado nas câmeras, no formato `±HH:MM`. A plataforma repassa a hora que a câmera informa, sem converter: todas as câmeras precisam estar neste fuso (ver `docs/platform-api.md`, *Datas*) |

Para subir: `cargo run` (ou `cargo run -- serve`).

## Identidade: o token

O app obtém o token no login deste servidor (ver *Login*) e o manda em `Authorization: Bearer <token>`. O servidor confere a assinatura e a validade (`exp`) e usa o campo `sub` como **ID do usuário na BSJ** (número).

- Só o algoritmo configurado é aceito, para impedir trocar RS256 por HS256 usando a chave pública como segredo.
- `exp` e `sub` são obrigatórios. `sub` precisa ter de 1 a 256 caracteres, sem caracteres de controle.
- Com `AUTH_JWT_ISSUER` ou `AUTH_JWT_AUDIENCE`, `iss` e `aud` passam a ser obrigatórios e conferidos.
- **O padrão é RS256.** A validação usa só a chave pública; a privada (`AUTH_JWT_SIGNING_KEY`) serve para o login assinar. HS256 funciona, mas usa o mesmo segredo para assinar e validar.
- Token com o claim `token_use` só passa como acesso se ele for `access`. O token de renovação (`token_use: "refresh"`) não abre as rotas, e o de acesso não renova.
- Com `AUTH_TOKENS_NOT_BEFORE`, `iat` passa a ser obrigatório e precisa ser igual ou posterior ao corte.

## Login

É assim que o app se autentica: o usuário entra com o **mesmo usuário e senha da plataforma do fornecedor** (BSJ), e o servidor emite o token que ele mesmo valida. A plataforma do fornecedor não emite tokens para terceiros, então não há outro emissor a integrar (#11).

**Vem ligado.** Com `AUTH_LOGIN_ENABLED=false` as rotas de login e renovação respondem 404 e o servidor só valida tokens (ver *Tokens de outro emissor*).

```json
POST /api/v1/auth/login
{ "username": "ana", "password": "..." }

200 {
  "token": "...", "token_type": "Bearer", "expires_in_secs": 3600,
  "refresh_token": "...", "refresh_expires_in_secs": 604800
}
```

- O servidor confere usuário e senha na BSJ (`POST /user/getUserKey`) e pega só o `userId`, que vira o `sub` do token. A `userKey` que a BSJ devolve **nunca é lida**: não é guardada, registrada nem repassada. A senha também não é guardada nem registrada.
- Credenciais erradas (inclusive usuário que não existe) dão `401` com `invalid_credentials`, sempre a mesma resposta. Falha da BSJ dá `502`/`503`, nunca "senha errada".
- Cada usuário (nome sem diferenciar maiúsculas) tem 5 tentativas por minuto, certas ou erradas. A sexta dá `429` com `Retry-After`. Isso também deixa um atacante travar o login de outro usuário por um minuto; é o preço de limitar tentativas sem saber o IP.
- O token de acesso vale `AUTH_TOKEN_TTL_SECS`. Para continuar sem pedir a senha de novo, o app usa o token de renovação (ver *Renovação*).
- Em RS256 e ES256 o servidor precisa da chave **privada**, o que tira a garantia de "só consegue validar". Na partida ele assina um token de acesso e um de renovação de teste e confere com `AUTH_JWT_KEY`; se as chaves não combinarem, não sobe.
- **A senha trafega até aqui:** só ligue o login atrás de HTTPS (ver *Produção*).

### Renovação

```json
POST /api/v1/auth/refresh
{ "refresh_token": "..." }

200 { "token": "...", "token_type": "Bearer", "expires_in_secs": 3600 }
```

- Só existe com o login ligado (senão, 404). Não usa `Authorization`: o token de renovação vai no corpo.
- A cada renovação o servidor confere na BSJ, sem cache, se o usuário ainda está na conta (`getChildVehicle`). Usuário excluído ou fora da conta (401 da BSJ) recebe `401` e precisa logar de novo. Falha da BSJ dá `502`/`503`, nunca "usuário inativo".
- Devolve só um novo token de acesso. O token de renovação **não muda**: vale `AUTH_REFRESH_TTL_SECS` a partir do login, e depois disso o app faz login de novo.
- Token inválido, expirado, anterior ao corte ou de acesso no lugar do de renovação: `401` com `unauthorized`.
- Cada usuário pode renovar 10 vezes por minuto. Acima disso, `429` com `Retry-After`.
- O app deve guardar o token de renovação no armazenamento seguro do sistema (Keychain, Keystore). Na versão web, evite `localStorage`: qualquer script injetado na página o leria.

## Revogação

O servidor não tem banco (fase 1), então não guarda lista de tokens revogados. Em vez disso:

- **Um usuário** (excluído ou tirado da conta na BSJ): perde o acesso quando o token de acesso expira, porque a renovação é recusada. Com `AUTH_TOKEN_TTL_SECS=900`, em até 15 minutos. As câmeras que ele via já somem em até `ACCESS_CACHE_TTL_SECS`, porque a lista vem da BSJ.
- **Todos de uma vez** (vazamento, incidente): defina `AUTH_TOKENS_NOT_BEFORE` com a hora atual e reinicie. Todo token de acesso e de renovação emitido antes é recusado, e todos fazem login de novo. Depois que os tokens antigos expirarem a variável pode sair.
- **Troca de senha não é detectada:** a BSJ não informa quando a senha muda, então quem já tem um token de renovação continua renovando até ele expirar (ou até o corte global). Ao trocar a senha por suspeita de vazamento, use também o corte global.
- Confirmado na plataforma real (2026-12-17, #26): a BSJ não tem subusuário desativado, só excluído, e a exclusão dá 401. Um usuário ativo sem nenhuma câmera responde "No Data" com `data: []`, o que conta como ativo: ele entra no app, mas a lista de câmeras vem vazia (#36).

## Rotação da chave

Para trocar a chave de assinatura sem derrubar quem está logado:

1. Gere o novo par de chaves (ou o novo segredo HS256).
2. Configure `AUTH_JWT_KEY` com a nova chave pública, `AUTH_JWT_SIGNING_KEY` com a nova privada e `AUTH_JWT_PREVIOUS_KEY` com a chave pública **antiga**. Reinicie.
3. Os tokens novos saem com a chave nova; os antigos continuam valendo até expirar.
4. Depois de `AUTH_REFRESH_TTL_SECS` (o prazo do token mais longo), remova `AUTH_JWT_PREVIOUS_KEY` e reinicie.

Se a chave antiga **vazou**, não use `AUTH_JWT_PREVIOUS_KEY`: troque a chave e todos fazem login de novo. Em HS256 vale o mesmo com o segredo anterior. Com tokens de outro emissor, a rotação segue o mesmo caminho, com a chave pública dele.

## Tokens de outro emissor (opcional)

A validação não depende do login: qualquer sistema que assine tokens com a chave configurada em `AUTH_JWT_KEY` (seguindo as regras de *Identidade*) abre as rotas. Hoje não há esse sistema; fica como opção para quando a fase 2 tiver usuários próprios ou surgir um emissor de verdade.

- Com `AUTH_LOGIN_ENABLED=false`, o servidor só valida e não precisa de `AUTH_JWT_SIGNING_KEY`.
- O `sub` precisa ser o ID numérico do usuário na BSJ, e o token não pode ter `token_use` diferente de `access`.
- Esses tokens não têm renovação aqui: valem até o `exp` deles, e só o corte global os derruba antes.
- Não há suporte a JWKS: a chave é fixa, por variável ou arquivo.

## Login: notas da plataforma

- `getUserKey` não troca a chave de API a cada chamada (testado em 2026-12-17 com um subusuário, #19): o login não invalida a `BSJ_API_KEY`. A conta principal não foi testada; prefira subusuários.
- **Login validado contra a plataforma real** (2026-12-17, depois da #38, com o login ligado por padrão): servidor local em HS256 com `AUTH_TOKEN_TTL_SECS=900` e um subusuário de teste sem câmeras, mantido no painel para testes futuros.

  | Teste | Resultado |
  |---|---|
  | Login com usuário e senha do subusuário | `200`, token de acesso de 900 s e de renovação de 604800 s |
  | Renovação com o token de renovação | `200`, novo token de acesso de 900 s |
  | `GET /devices` com o token de acesso | `200 []` (usuário sem câmeras, #36) |
  | `GET /devices` com o token de renovação | `401 unauthorized` |
  | Renovação com o token de acesso | `401 unauthorized` |
  | Câmera, alertas e vídeo de uma câmera fora da lista | `404 not_found` |
  | `GET /alarms` | `200`, lista vazia |
  | Login com usuário inexistente | `401 invalid_credentials` |

  Depois, com a EH80 online e atribuída ao subusuário no painel (campo *Account* da câmera):

  | Teste | Resultado |
  |---|---|
  | `GET /devices` | `200`, 1 câmera |
  | `GET /devices/{id}` | `200`, estado `parked`, posição GNSS, velocidade, rumo, altitude, hora da câmera e sinal |
  | `GET /devices/{id}/alarms` e `?active=true` | `200`, vazio (nenhum alarme nas últimas 24 h) |
  | `GET /alarms` | `200`, vazio; antes, `429 quota_exceeded` com `Retry-After`, porque a cota de 3 por minuto já tinha sido gasta pelos testes |
  | `GET /devices/{id}/video` | `200`, com `device_id`, `token`, `expires_in_secs`, `max_session_secs` (300) e `codetype` |

  A conta principal continua vendo a câmera em `getChildVehicle`. A reprodução do vídeo e os comandos (`wake`, `snapshot`) não foram testados.

## Permissões: quais câmeras o usuário vê

A cada pedido, o servidor pergunta à BSJ quais câmeras o usuário tem: `GET /vehicle/getChildVehicle?userId=<sub>`, que lista as câmeras do usuário e as dos subusuários dele. A resposta fica em cache por `ACCESS_CACHE_TTL_SECS` (60 s por padrão), então uma câmera revogada some em até esse tempo.

- Usa a chave principal de `BSJ_API_KEY`. O `sub` precisa ser um usuário dessa conta ou abaixo dela.
- `sub` que não é número, usuário fora da conta (401 da BSJ) ou resposta sem dados contam como **sem câmeras**.
- IDs de câmera inválidos na resposta (fora de 1 a 32 letras e números) são ignorados e registrados no log.
- Chave inválida, limite de requisições ou queda da plataforma **não** viram "sem câmeras" nem entram no cache: o cliente recebe `502`, `503` ou `504`.

## Endpoints

Tudo em `/api/v1` exige `Authorization: Bearer <token>`. Erros têm sempre o formato `{ "error": { "code": "...", "message": "..." } }`.

| Método | Caminho | Função |
|---|---|---|
| GET | `/health` | Saúde do servidor (sem token) |
| POST | `/api/v1/auth/login` | Troca usuário e senha por um token (sem token; 404 com `AUTH_LOGIN_ENABLED=false`) |
| POST | `/api/v1/auth/refresh` | Troca o token de renovação por um novo token de acesso (só com o login ligado, sem `Authorization`) |
| GET | `/api/v1/devices` | Estado das câmeras do usuário |
| GET | `/api/v1/devices/{id}` | Estado de uma câmera |
| POST | `/api/v1/devices/{id}/commands` | Envia comando. Devolve 202 e `{ "command_id" }` |
| GET | `/api/v1/devices/{id}/commands/{command_id}` | Resultado: `pending`, `succeeded` ou `failed` |
| GET | `/api/v1/devices/{id}/video` | Token temporário de vídeo (5 minutos), com cota por usuário (ver *Vídeo*) |
| GET | `/api/v1/devices/{id}/alarms` | Alertas de uma câmera (intervalo e paginação) |
| GET | `/api/v1/alarms` | Alertas de todas as câmeras do usuário |

### Comandos

```json
{ "command": "wake" }
{ "command": "snapshot", "channel": 1, "resolution": 1 }
{ "command": "report_interval", "acc_on_secs": 30, "acc_off_secs": 3600 }
```

`channel` vai de 0 a 16 (padrão 1) e `resolution` de 1 a 8 (padrão 1). Para vídeo com a câmera dormindo (AOV), envie `wake` antes.

`report_interval` define o intervalo de envio de posição, em segundos, com a ignição ligada (`acc_on_secs`) e desligada (`acc_off_secs`). Os dois são obrigatórios; cada um é `0` (desliga o envio naquele estado) ou de 3 a 10.800. O servidor manda à câmera o comando de texto `*reint#1,<ligado>,<desligado>*` (com os asteriscos) por `GET /command/textDownload`, como indicou o suporte da BSJ (o `1` é o link TCP1, onde fica a plataforma).

## Alertas

Alarmes comuns (excesso de velocidade, bateria etc.) e eventos de IA (ADAS, DMS, BSD, com foto ou vídeo), vindos de `getAlarmInfo` e `recentlyAdasList` da BSJ. As duas rotas exigem token. `/devices/{id}/alarms` responde 404 para câmera sem acesso; `/alarms` só consulta as câmeras do usuário e devolve lista vazia, sem chamar a plataforma, se ele não tem nenhuma.

| Parâmetro | Padrão | Função |
|---|---|---|
| `from`, `to` | últimas 24 h até o início do minuto atual | Intervalo, em RFC 3339 (`2026-12-12T00:00:00Z`). `from` antes de `to`, no máximo 31 dias |
| `active` | `false` | `true` traz só alarmes comuns das últimas 24 h, **incluindo os ainda ativos** (`ended_at` nulo), pela `recentlyList`. A janela é fixa: combinar com `from`, `to` ou `source=ai` dá 400 |
| `source` | `all` | `general` (alarmes comuns), `ai` (eventos de IA) ou `all` |
| `page` | 1 | De 1 a 10000 |
| `page_size` | 50 | De 1 a 100. Vale **por origem**: com `source=all` uma página pode trazer até o dobro |

Valor inválido responde 400. A resposta ordena do mais recente para o mais antigo dentro da página:

```json
{
  "items": [{
    "id": "1717013641667051520",
    "device_id": "01234567890",
    "device_name": "cam",
    "source": "ai",
    "kind_id": 207,
    "kind": "Road Departure",
    "time": "2026-12-11T23:00:00+00:00",
    "ended_at": null,
    "duration": "0s",
    "coordinates": { "latitude": -23.55, "longitude": -46.63 },
    "speed_kmh": 47.0,
    "heading_deg": null,
    "image_url": "/img/a.jpg",
    "video_url": null
  }],
  "page": 1,
  "page_size": 50,
  "total": 1
}
```

- `total` soma as origens consultadas. `time` é `null` quando a plataforma não dá uma hora legível, e `coordinates` é `null` sem posição (0,0 conta como sem posição). `image_url` e `video_url` são os caminhos que a plataforma informa, sem alteração (não confirmados com dados reais). `kind` vem em inglês.
- A BSJ **não informa nível de gravidade** nesses endpoints, então não há campo `level`.
- Alarmes ainda ativos (sem fim) não vêm de `getAlarmInfo`: use `active=true`. Eventos de IA não têm "ativos", então `active` não os traz.
- A hora dos alarmes comuns é a hora da câmera, lida no fuso de `BSJ_DEVICE_UTC_OFFSET` (ver `docs/platform-api.md`). Câmeras em outro fuso ficam com a hora errada.

### Limite de chamadas à BSJ

`getAlarmInfo` e `recentlyAdasList` aceitam 5 chamadas por minuto cada, **para a chave inteira**, ou seja, todos os usuários do app dividem esse orçamento. O servidor se protege assim (`AlarmLimits`, `src/bsj/alarms.rs`):

- **Cache de 30 s** por consulta idêntica (mesmas câmeras, tipos, intervalo e página). `from` e `to` entram na chave arredondados ao minuto, então pedidos feitos com "agora" em segundos diferentes dividem a resposta. Só respostas de sucesso entram. A lista de tipos de alarme (`getAlarmType`) fica em cache por 1 hora.
- **Contador local** por endpoint: no máximo 5 chamadas em 60 s. Ao esgotar, o servidor não chama a plataforma e responde `503` com `Retry-After` (segundos até liberar uma vaga) e `{ "error": { "code": "rate_limited" } }`. O `503` da própria plataforma tem o mesmo formato, com `Retry-After: 5`.
- Cada pedido de `source=all` gasta uma chamada em cada endpoint. O app deve consultar com pouca frequência e reaproveitar `from` e `to` (o padrão já é arredondado ao minuto, para cair no cache).
- **Cota por usuário:** cada usuário (`sub` do token) pode fazer `ALARM_USER_LIMIT_PER_MIN` pedidos de alertas por minuto (3 por padrão), nas duas rotas juntas e contando também os que o cache atende. Acima disso, `429` com `Retry-After` e `{ "error": { "code": "quota_exceeded" } }`, sem tocar na plataforma. Pedidos recusados (400, 404) e de usuário sem câmeras não gastam a cota. Assim um usuário não esgota o orçamento dos outros. Com muitos usuários o orçamento global ainda pode acabar, e aí vale o `503` acima; o limite por usuário deve ficar abaixo de 5 dividido pelo número de usuários ativos ao mesmo tempo.

## Segurança

- **Controle de acesso por câmera.** Câmera que o usuário não tem responde **404**, como se não existisse, para não revelar quais IDs existem.
- **Tokens.** Validados com o algoritmo fixo da configuração. Token expirado, de outra chave ou sem `sub` dá `401`.
- **IDs de câmera** só aceitam letras e números, porque a plataforma recebe listas separadas por vírgula. Um ID com vírgula consultaria outras câmeras. IDs de comando só aceitam letras, números e hífen.
- **Erros da plataforma** viram mensagens genéricas para o cliente. Os detalhes ficam só no log, e nenhuma chave é registrada.
- **Token de vídeo.** É do tipo "da conta" na plataforma. O servidor só o entrega para quem tem acesso à câmera pedida, dentro da cota de vídeo (ver *Vídeo*).
- **Cabeçalhos em toda resposta:** `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Content-Security-Policy: default-src 'none'; frame-ancestors 'none'`, `Referrer-Policy: no-referrer` e `Cache-Control: no-store` (dados por usuário não ficam em cache de proxy nem de navegador). O `Strict-Transport-Security` fica no proxy, que é quem fala HTTPS.
- **Limite de corpo:** 16 KiB por requisição. Acima disso, `413` com `{ "error": { "code": "payload_too_large" } }`.

## Vídeo

O vídeo é o que mais gasta o chip da câmera: o stream secundário consome de 2 a 2,7 MB por minuto (medido em 2026-12-16), e o principal bem mais. O stream passa direto entre o player e a plataforma, então o servidor não consegue cortá-lo. Ele controla o que dá (#22). Resposta de `GET /api/v1/devices/{id}/video`:

```json
{ "device_id": "...", "token": "...", "expires_in_secs": 300, "max_session_secs": 300, "codetype": 1 }
```

- **Cota por usuário:** cada usuário pode pedir `VIDEO_SESSIONS_PER_DAY` tokens de vídeo a cada 24 h (10 por padrão), em janela deslizante e somando todas as câmeras dele. Acima disso, `429` com `quota_exceeded` e `Retry-After`. Pedido de câmera sem acesso (404) não conta. A cota fica na memória e zera quando o servidor reinicia.
- **`max_session_secs`:** o app deve fechar o player depois desse tempo (`VIDEO_MAX_SESSION_SECS`). O token só vale para abrir a conexão: um stream aberto continua até alguém fechar, mesmo depois de o token vencer.
- **`codetype`:** valor para o `param` do iframe. `1` é o stream secundário (1280x720), que gasta menos que o principal.
- O app deve avisar que o vídeo consome a franquia de dados da câmera e não reabrir o player sozinho.

## CORS

A versão web roda em outro domínio, então o navegador só deixa ela chamar a API se o servidor permitir. Com `CORS_ALLOWED_ORIGINS` vazio (o padrão) nenhum cabeçalho de CORS é enviado: o app mobile funciona normalmente, e navegadores barram pedidos de outros sites.

- Liste as origens exatas, com esquema e porta: `https://app.exemplo.com`. Sem caminho, sem barra no fim, em minúsculas. `*` não é aceito, e origem inválida impede a partida.
- Métodos `GET` e `POST`; cabeçalhos `Authorization` e `Content-Type`; `Retry-After` exposto para o app ler. O preflight fica em cache por 10 minutos.
- Sem credenciais de navegador (`Access-Control-Allow-Credentials` não é enviado): o token vai no cabeçalho, não em cookie.
- O CORS não é controle de acesso: ele só protege usuários de navegador. Quem chama a API fora do navegador continua precisando do token.

## Produção: HTTPS e proxy reverso

O servidor fala **HTTP puro**. Fora da rede local ele precisa ficar atrás de um proxy reverso com HTTPS, porque o token (e, com o login, a senha) trafega em cada pedido. Se `BIND_ADDR` não for de loopback, o servidor avisa no log.

- Deixe `BIND_ADDR=127.0.0.1:3000` (o padrão) e exponha só a porta 443 do proxy. Feche a 3000 no firewall se o proxy estiver em outra máquina.
- O proxy cuida do certificado, do redirecionamento de HTTP para HTTPS e do HSTS.
- O servidor não lê `X-Forwarded-For` nem `X-Forwarded-Proto`: os limites são por usuário, não por IP.
- Bloqueie a porta 80 do servidor ou redirecione para HTTPS; o app nunca deve usar `http://` fora da rede local.

Com o [Caddy](https://caddyserver.com/), que obtém e renova o certificado sozinho:

```caddyfile
api.exemplo.com {
	encode gzip
	header Strict-Transport-Security "max-age=31536000; includeSubDomains"
	request_body {
		max_size 16KB
	}
	reverse_proxy 127.0.0.1:3000
}
```

Com o nginx (certificado do Let's Encrypt via `certbot`):

```nginx
server {
    listen 80;
    server_name api.exemplo.com;
    return 301 https://$host$request_uri;
}

server {
    listen 443 ssl;
    http2 on;
    server_name api.exemplo.com;

    ssl_certificate     /etc/letsencrypt/live/api.exemplo.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/api.exemplo.com/privkey.pem;
    ssl_protocols       TLSv1.2 TLSv1.3;

    add_header Strict-Transport-Security "max-age=31536000; includeSubDomains" always;
    client_max_body_size 16k;

    location / {
        proxy_pass http://127.0.0.1:3000;
        proxy_set_header Host $host;
        proxy_read_timeout 60s;
    }
}
```

As chaves (`BSJ_API_KEY`, chaves do JWT) ficam em variáveis de ambiente do serviço ou em arquivos lidos com `_FILE`, com permissão só para o usuário do serviço.

## Limitações conhecidas

- **Resultado de comando.** A rota exige acesso à câmera, mas a plataforma identifica o comando só pelo UUID, então o servidor não consegue conferir que ele é mesmo daquela câmera. Quem tem acesso a uma câmera e adivinhasse o UUID de um comando de outra poderia ler o resultado. O UUID não é adivinhável na prática, e o resultado é só "sucesso ou falha".
- Sem HTTPS próprio: em produção, use um proxy reverso (ver *Produção*).
- Sem revogação de um token específico: um usuário excluído perde o acesso quando o token de acesso expira, e a troca de senha não é detectada (ver *Revogação*). Use `AUTH_TOKEN_TTL_SECS` curto.
- Tokens de outro emissor não têm renovação aqui; só o corte global e a validade deles valem.
- A plataforma do fornecedor não emite tokens para terceiros: o app depende do login deste servidor, com as credenciais da BSJ (#11).
- **Validado contra a plataforma real** (2026-12-12) nas rotas de leitura: as câmeras do usuário vêm de `getChildVehicle` e `GET /devices` devolve a câmera cadastrada. Em 2026-12-17, com a câmera online, o estado e o token de vídeo também responderam certo (ver *Login: notas da plataforma*). Os comandos (`wake`, `snapshot`) e a reprodução do vídeo ainda não foram testados.
- **Alertas:** validados contra a plataforma real só no caso vazio (nenhum alarme no período, inclusive com a câmera online em 2026-12-17): `getAlarmType`, `getAlarmInfo` e `recentlyAdasList` responderam sem erro de formato. Os campos de um alarme real vêm da documentação e dos testes com respostas simuladas.
- O cache, o contador de alertas e a cota por usuário ficam na memória do processo: reiniciar o servidor zera os três.
