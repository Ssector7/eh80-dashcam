# API da plataforma (BSJ Monitor API)

Documentação oficial: https://y.gpstracktech.com/api-docs/index.html

Este arquivo resume a API com todos os endpoints, e detalha os que importam para a câmera EH80 (cadastro, localização, vídeo, alarmes, comandos). Para os demais, consulte a documentação oficial.

## Convenções

| Item | Valor |
|---|---|
| Base da API | `https://y.gpstracktech.com/api` |
| Base do vídeo (páginas) | `https://y.gpstracktech.com` |
| Formato | UTF-8, JSON, `Content-Type: application/json` |
| Datas | `yyyy-MM-dd HH:mm:ss`, sem fuso (a documentação diz UTC; ver abaixo) |

Exemplo: `/vehicle/getVehicleList` fica em `https://y.gpstracktech.com/api/vehicle/getVehicleList`.

### Datas e fuso da câmera

A documentação diz que as datas são UTC, mas a plataforma **repassa a hora que a câmera informa, sem converter**. Confirmado em 2026-12-14 com a câmera configurada em horário de Brasília no Configurator: o `devTime` do `getRealTimeInfo` e o `startTime`/`endTime` do `recentlyList` vieram em UTC-3. Campos gerados pelo servidor da plataforma podem usar outro fuso: o `createTime` do `getAvSdkTempTk` veio em UTC+8.

O cliente lê e envia as horas da câmera no fuso de `BSJ_DEVICE_UTC_OFFSET` (padrão `-03:00`). Isso vale para o `devTime` e para o intervalo das consultas de alarmes. **Todas as câmeras precisam estar nesse mesmo fuso**: uma câmera com outro fuso fica com a hora errada, sem aviso. O fuso pode ser definido no Configurator ou por `GET /command/timezoneSet`.

### Cabeçalhos obrigatórios (todas as chamadas)

| Cabeçalho | Valor |
|---|---|
| `key` | chave da API do usuário (segredo) |
| `version` | `1.0` |
| `Accept-Language` | `en`, `pt`, `es`, `zh_CN`, `fr`, `de`, `ru` e outros |

### Resposta

```json
{ "code": 200, "data": {}, "msg": "Success", "total": null, "extend": null }
```

`total` só vem preenchido em relatórios paginados. Em erro, alguns endpoints devolvem também `subCode` (ex.: `access.code.mission`).

| `code` | Significado |
|---|---|
| 200 | Sucesso |
| 400 | Parâmetro inválido |
| 401 | Sem permissão |
| 500 | Falha no servidor |
| 503 | Requisições demais (usar retry com backoff) |
| 504 | Chave ausente ou inválida |
| 505 | Timeout |

### Autenticação

A chave é gerada na plataforma, com conta principal: *Monitor > Account > Edit > API Key*, informando o IP de origem. Também dá para obter por `POST /user/getUserKey` com usuário e senha. A documentação diz que a chamada não usa o cabeçalho `key`, mas **na prática ela exige**: sem ele a plataforma responde `504 Access code missing`, e com uma chave inválida `504 Author key invalid`. Com a chave válida e credenciais erradas: `{ "code": 400, "msg": "The user name or password is incorrect" }` (confirmado contra a API real, com um usuário que não existe). Resposta certa: `data` com `userId` e `userKey`. **A `userKey` não muda a cada chamada** (testado em 2026-12-17 com um subusuário descartável, #19): duas chamadas seguidas devolveram a mesma chave, a primeira continuou valendo e a `BSJ_API_KEY` da conta principal não foi afetada.

**Subusuários (testado em 2026-12-17, #26):**
- Não existe "desativar": no painel e na API um subusuário só pode ser editado (dados e permissões por módulo) ou excluído.
- `getChildVehicle` para um subusuário **ativo sem câmeras** responde `{"code":200,"msg":"No Data","data":[]}`.
- Depois da exclusão, `getChildVehicle`, `getOne` e `getUserDevice` com o ID dele respondem HTTP 200 com `{"code":401,"msg":"No permission operate user"}`.
- **`GET /user/getOne` devolve a senha do subusuário em texto puro** (campo `password`). Quem tem a chave da conta lê a senha de todos os subusuários. Nunca registre essa resposta em log.
- `GET /user/getCurrentUser` também traz um campo `password`, agora da conta dona da chave. Mesmo cuidado.
- Trocar o *Account* de uma câmera para um subusuário (painel, edição da câmera, que também pede o grupo do novo dono) faz o `getChildVehicle` do subusuário listar a câmera, e o da conta principal continua listando (testado em 2026-12-17).

**A chave dá controle total** sobre usuários, organizações e dispositivos da conta. Nunca a coloque no repositório. Use a variável de ambiente `BSJ_API_KEY`.

Para o SDK de vídeo no navegador, não exponha a chave: use o token temporário (ver *Vídeo*).

**Campo IP da chave (confirmado na prática).** A plataforma valida o IP de origem de cada chamada. O balão do "?" ao lado do campo começa com "Set the allowed access IP. Set it to 127.0.0.1 me…" (o resto do texto não foi lido). O que observamos:

| IP no campo | Resultado |
|---|---|
| `127.0.0.1` | A chave funciona **de qualquer origem**, ou seja, sem restrição de IP |
| IP público da máquina | `401 IP verification failed`, mesmo com o IP certo (a plataforma enxerga outra origem, por exemplo CGNAT) |
| chave gerada com o campo vazio ou errado | `504 Author key invalid` (`access.code.invalid`) |

Com `127.0.0.1` a trava de IP deixa de existir, então a chave exige cuidado redobrado. Em produção, use um servidor com IP fixo, registre esse IP e confirme com o fornecedor qual endereço ele enxerga.

### Limites de taxa

| Endpoint | Limite |
|---|---|
| `GET /track/getTrackList` | 2 chamadas por minuto por usuário; um dispositivo e até 7 dias por consulta |
| `POST /alarm/getAlarmInfo` | 5 chamadas por minuto por usuário |
| `POST /alarm/recentlyAdasList` | 5 chamadas por minuto por usuário |

Acima disso a API devolve 503. O "usuário" é o dono da chave: como o servidor usa uma chave só, o limite vale para **todos** os usuários do app juntos (ver `docs/server.md`, *Alertas*).

## Fluxo para colocar a câmera EH80 para funcionar

1. `GET /vehicle/getTerminalType`: achar o modelo da câmera e o protocolo (esperado: 808, `key: 1`).
2. `GET /vehicle/getDeviceType`: escolher o tipo de objeto (`vehicleType`).
3. `GET /group/list` (ou `POST /group/add`): obter o `groupId`.
4. `POST /vehicle/addVehicle`: cadastrar com `terminalNo` = Device ID da câmera (11 dígitos no protocolo 808).
5. Configurar o `Tcp1` da câmera no Configurator para o servidor da plataforma.
6. `POST /monitor/getRealTimeInfo`: ver se a câmera ficou online.

## Índice de endpoints

### Dispositivos

| Método | Caminho | Função |
|---|---|---|
| POST | `/vehicle/addVehicle` | Adicionar dispositivo |
| POST | `/vehicle/updateVehicle` | Modificar |
| GET | `/vehicle/delVehicle` | Excluir |
| GET | `/vehicle/getVehicle` | Dados de um dispositivo |
| GET | `/vehicle/getVehicleList` | Listar por grupo (`groupId`) |
| GET | `/vehicle/getChildVehicle` | Listar por usuário |
| GET | `/vehicle/getTerminalType` | Modelos e protocolos suportados |
| GET | `/vehicle/getDeviceType` | Tipos de objeto |
| POST | `/vehicle/transferVehicle` | Mover ou transferir |
| POST | `/vehicle/vehicleRecharge` | Renovar |

### Grupos

| Método | Caminho | Função |
|---|---|---|
| POST | `/group/add` | Criar grupo |
| POST | `/group/modify` | Modificar |
| GET | `/group/remove` | Excluir |
| GET | `/group/one` | Um grupo |
| GET | `/group/list` | Listar grupos do usuário |
| GET | `/monitor/getUserDevice` | Grupos e dispositivos de um usuário |

### Usuários

| Método | Caminho | Função |
|---|---|---|
| POST | `/user/addUser` | Criar subusuário |
| POST | `/user/updateUser` | Atualizar |
| GET | `/user/delUser` | Excluir |
| GET | `/user/getUserTree` | Listar usuários |
| GET | `/user/getCurrentUser` | Usuário atual |
| GET | `/user/getOne` | Detalhes de um subusuário |
| POST | `/user/getUserKey` | Obter ID e chave com usuário e senha |

### Localização

| Método | Caminho | Função |
|---|---|---|
| POST | `/monitor/getRealTimeInfo` | Posição e estado em tempo real |
| GET | `/track/getTrackList` | Trajetória histórica |

### Vídeo

| Método | Caminho | Função |
|---|---|---|
| POST | `/video/devRecordQuery` | Listar gravações no cartão do dispositivo |
| POST | `/video/devFtpUpload` | Mandar o dispositivo enviar gravações por FTP |
| GET | `/cmd/getUploadResult` | Status do envio FTP |
| GET | `/video/monthlyCalendar` | Dias do mês com gravação |
| GET | `/video/getAvSdkTempTk` | Token temporário (5 min) para o SDK de áudio e vídeo |
| GET | `/#/videoapi/demo` | Página de demo (frontend) |
| GET | `/#/videoapi/demo/doc` | Guia de vídeo (frontend, sem chave) |

### Relatórios e alarmes

| Método | Caminho | Função |
|---|---|---|
| GET | `/alarm/getAlarmType` | Tipos de alarme (IDs) |
| POST | `/alarm/recentlyAdasList` | Eventos de IA recentes |
| POST | `/alarm/recentlyList` | Alarmes recentes (ativos) |
| POST | `/alarm/getAlarmInfo` | Alarmes em um intervalo |
| POST | `/parkingReport/list` | Paradas |
| POST | `/drivingReport/list` | Condução |
| POST | `/mileageReport/list` | Quilometragem |
| POST | `/multi/list` | Multimídia (fotos e vídeos enviados) |

### Comandos ao dispositivo

Todos devolvem `successList` (com `terminalNo` e `commandNo`) e `failList`. O resultado vem depois, por `GET /command/getResult?commandNo=` ou `POST /command/getBatchResult`.

| Método | Caminho | Função |
|---|---|---|
| GET | `/command/propertiesQuery` | Atributos do terminal |
| GET | `/command/wakenDevice` | Acordar dispositivo |
| GET | `/command/workModeCodeSet` | Modo de trabalho |
| GET | `/command/instantShot` | Tirar foto agora |
| POST | `/command/timingPhotoSet` | Fotos temporizadas |
| GET | `/command/locationIntervalSet` | Intervalo de envio de posição (só protocolo *wear*, não a EH80) |
| GET | `/command/backParamSet` | Intervalo de envio de posição com ignição ligada e desligada |
| GET | `/command/timezoneSet` | Fuso horário |
| GET | `/command/textDownload` | Texto ao dispositivo |
| POST | `/command/customVoiceDownLoad` | Voz personalizada |
| GET | `/command/travelParamSet` | Excesso de velocidade |
| GET | `/command/requestCallSos` | Chamada SOS |
| GET | `/command/phoneMonitor` | Escuta por telefone |
| POST | `/command/outputControlSet` | Saída (output) |
| POST | `/command/adasParamSet` | Parâmetros ADAS |
| POST | `/command/dmsParamSet` | Parâmetros DMS |
| GET | `/command/bsdParamSet` | Parâmetros BSD |
| POST | `/command/remoteOperateTerminal` | Operação remota do terminal |
| GET | `/command/getResult` | Resultado de um comando |
| POST | `/command/getBatchResult` | Resultado em lote |

Outros comandos documentados, mais específicos de veículo: bluetooth, combustível, CAN bus, calibração AIN, peso, temperatura, zerar quilometragem, corte de óleo e energia, localização para protocolo *wear* (`/command/locationInfoGet`, que **só serve ao protocolo wear**, não à EH80).

### Geofence

`GET /path/list`, `GET /path/one`, `POST /path/add`, `POST /path/modify`, `GET /path/remove`.

### Voz

`POST /voice/addVoice`, `GET /voice/getVoice`.

## Detalhes dos endpoints principais

### Cadastro: `POST /vehicle/addVehicle`

| Campo | Tipo | Obrig. | Observação |
|---|---|---|---|
| `groupId` | number | sim | Do `/group/list` |
| `plate` | string | sim | Nome do dispositivo |
| `vehicleType` | number | sim | Tipo de objeto (carro, caminhão etc.), de `/vehicle/getDeviceType`. Não é o modelo da câmera: a EH80 está cadastrada com `1` |
| `terminalNo` | string | sim | Device ID. Protocolo 1 (808): 11, 12 ou 20 dígitos. Protocolos 2 a 6: 15 dígitos |
| `terminalType` | string | sim | `name` de `/vehicle/getTerminalType` |
| `cameraNum` | number | sim | Número de câmeras (0 se não for de vídeo). EH80: 1 |
| `protocol` | number | sim | 1=808, 2=GT06, 3=V3, 4=WEAR, 5=Teltonika, 6=JIMI |
| `plateColor` | string | sim | Cor da placa |
| `sim`, `serviceCode`, `Description`, `frameNo` | string | não | `frameNo` (VIN) é único no sistema |

Campos de motorista estão em desuso. Erro comum: `{ "code": 400, "msg": "Device name already exists" }`.

### Modelos: `GET /vehicle/getTerminalType`

Devolve, por modelo: `name`, `terminalTypeAlias`, `protocols` (`value` e `key`), `cameraNum` padrão e `cameraLine` padrão (ex.: `"[1,2,3,4]"`). Use o `name` exato em `terminalType` do `addVehicle`.

### Tempo real: `POST /monitor/getRealTimeInfo`

Corpo: `{ "queryType": "0", "queryParams": ["nome-ou-id"] }`. `queryType`: 0 = nome, 1 = Device ID. Aceita vários dispositivos.

Resposta (`data`): `requestTime`, `onlineNum`, `offlineNum`, `bkdCount` e `list[]`. Cada item traz, entre outros:

| Campo | Significado |
|---|---|
| `vehicleState` | 0 offline, 1 em movimento, 2 parado, 3 nunca ficou online, 4 expirado, 5 ocioso |
| `lon`, `lat`, `speed`, `direct`, `high`, `mileage` | Posição, velocidade (km/h), direção, altitude, quilometragem |
| `posState` | 0 sem posição, 1 GPS, 2 Wi-Fi, 3 várias torres, 4 uma torre, 5 desconhecido. O 5 não está no PDF; o fornecedor confirmou o significado (issue #10) |
| `devTime` | Hora do dispositivo |
| `power`, `accState` | Bateria e estado do ACC (0 ligado, 1 desligado) |
| `gsmSin`, `gsmSinMode`, `netModel` | Sinal, qualidade (0 a 3) e rede (1 2G, 2 3G, 3 4G) |
| `alarm`, `videoAlarm` | Alarmes |
| `videoType`, `cameraNum`, `cameraLine` | Dispositivo de vídeo e canais |
| `expireDate` | Validade do serviço |

### Trajetória: `GET /track/getTrackList`

Parâmetros de consulta: `beginTime`, `endTime` (até 7 dias), `queryType` (0 nome, 1 ID), `queryParam`, `filterTime` (minutos de parada), `stopStatus` (0 filtra, 1 não filtra), `posStatus` (0 só com posição, 1 tudo, 2 só sem posição).

Resposta: `baseInfo` do dispositivo e `trackList[]` com `devTime`, `lon`, `lat`, `speed`, `direct`, `mileage`, `accState`, `positionState` (1 com posição, 0 sem posição: não usa os códigos do `posState`; documentação oficial, confirmado na trilha real, #28), `runState` (1 andando, 2 parado, 3 ocioso), `stopTime`, `typeAlarm`, `alarmLevelInt` (1 grave a 4 aviso), `returnPass` (1 = dado reenviado depois), `pointType` (1 ocioso, 2 parada), entre outros. Também `trackTotal`, `runTime`, `firstTime`, `lastTime`.

### Vídeo

- **Ao vivo e playback:** é feito no **navegador**, por iframe da página `https://y.gpstracktech.com/#/videoapi/demo` ou pelo SDK de áudio e vídeo. Há SDK separado para Android e iOS. A documentação de vídeo fica em `/#/videoapi/demo/doc` e não exige chave.
- **Sem stream direto:** a BSJ confirmou em 2026-12-17 que não há URL de stream (HLS, FLV, WebRTC) para player próprio: só o iframe e o SDK. Player próprio só com o servidor JT1078 da fase 2 (`docs/architecture.md`).
- **SDK mobile não suporta a EH80:** a BSJ confirmou em 2026-12-14 que a EH80 ainda não é suportada pelo SDK de Android e iOS ("currently not supported, we have to add it to the SDK"), sem previsão. Para o app sobram o iframe em WebView e o servidor JT1078 próprio (issue #4).
- **Token temporário:** `GET /video/getAvSdkTempTk` devolve `tempTk` (válido por 5 minutos), para usar no SDK no lugar da chave real.
- **Iframe testado com a EH80 (2026-12-14):** ao vivo e playback funcionam embutidos em outra origem, com o `tempTk` no lugar da chave.
  - Ao vivo: `https://y.gpstracktech.com/#/videoapi/real?param=<RealParam>&config=<StreamConfig>&videoFormat=98&isSleep=0&t=<ms>`. Playback: `/#/videoapi/rec` com `begintime`/`endtime` vindos do `devRecordQuery`. `param` e `config` vão como JSON (`JSON.stringify`); os tipos estão em `/#/videoapi/demo/doc`.
  - `config`: `{"url":"wss://y.gpstracktech.com/videows/","apiToken":"<tempTk>","apiName":"<nome livre>","lang":"en"}`. `param` ao vivo: `{"device":"<ID>","channel":1,"codetype":1}` (`codetype` 0 principal, 1 secundário).
  - Stream secundário 1280x720 a 25 fps; principal 1920x1080. H264. O player começa mudo, por isso o autoplay passa.
  - **Consumo medido (2026-12-16):** stream secundário, cena noturna e parada, de 34 a 45 KB/s, cerca de 2 a 2,7 MB por minuto (#22). Ao vivo funciona com o carro estacionado e a ignição desligada.
  - O texto sobreposto ao vídeo (placa e canal) vem da configuração da câmera, não do cadastro da plataforma: a nossa mostrava `EBW1G45` com a placa cadastrada `EBW1G75`. Corrigido em 2026-12-16 com o comando de texto `*plate#EBW1G75*` (ver *Comandos de texto com a câmera em AOV*).
  - **Sem áudio:** nenhum dos dois streams trouxe áudio, embora a câmera tenha microfone e o `audioIn` esteja ligado (#25). O suporte lembrou que o player começa mudo, mas no teste de 2026-12-14 o player já indicava `hasAudio: false` e 0 bytes de áudio com o som ligado. Refazer depois da atualização de firmware.
  - **Validade do token:** o token só vale para abrir a conexão. Um stream aberto continua depois dos 5 minutos, mas uma conexão nova com token vencido falha com "Not logged in". Pedir o token de novo antes do vencimento devolve o **mesmo** token, com o mesmo `createTime`, sem renovar o prazo. Peça o token logo antes de abrir o player.
  - O vídeo estica para preencher o iframe: o container precisa ter proporção 16:9.
  - Testado em navegador desktop e com viewport e user agent de Android emulados. WebView real em Android e iOS (tela cheia, autoplay no iOS) ainda não foi testado (issue #24).
- **Dispositivo dormindo (AOV):** antes de pedir vídeo ao vivo, acorde-o com `GET /command/wakenDevice?terminalNo=<ID>`. Ao acordar ele envia a posição na hora. Vários IDs separados por vírgula.
- **Gravações no cartão:** `POST /video/devRecordQuery` com `startTime`, `endTime`, `queryType`, `queryParam`, `channelNo`. Devolve `listFile[]` com `deviceId`, `channel`, `begintime`, `endtime` (formato `yyyyMMddHHmmss`) e `datatype` (0 áudio e vídeo, 1 áudio, 2 vídeo).
- **Calendário:** `GET /video/monthlyCalendar?terminalNo=<ID>&yearMonth=yy-MM` devolve os dias com gravação, ex.: `"4,20,21"`.
- **Gravação parada:** a EH80 grava no cartão sem parar, mesmo com a ignição desligada (arquivos contínuos no `devRecordQuery`). Em 2026-12-16 o `monthlyCalendar` respondeu `505 response timeout`.
- **Baixar gravação por FTP:** `POST /video/devFtpUpload` (`startTime`, `endTime`, `queryType`, `queryParam`, `channel`, `datatype`, `codetype` 1 stream principal ou 2 secundário) devolve um `uuid`. Acompanhe em `GET /cmd/getUploadResult?uuid=` (`status`: 0 sucesso com `url`, 1 falha, 2 em andamento, 3 sem arquivo). Os arquivos aparecem depois em `/multi/list`. **O servidor FTP é o da plataforma e não pode ser trocado.**

### Fotos e multimídia

- `GET /command/instantShot?terminalNo=<ID>&text=<canal>,<resolução>`: tira uma foto agora (canal 0 a 16, resolução 1 a 8). Parâmetro opcional `time`.
  - **Com a EH80 (2026-12-16, carro parado):** `text=1,2` falhou na hora (`NoResponse`); `text=1,1` respondeu `SUCCESS`, mas **a foto não apareceu** em `/multi/list` nem em *Reports > Multimedia*. O comando JT808 0x8801 tem um *save flag* (1 guarda no cartão, 0 envia na hora) que nem a API nem a plataforma deixam escolher; suspeita: a foto fica no cartão (#30).
- `POST /multi/list`: lista fotos (`type` 0) e vídeos (`type` 1) enviados. Campos: `startTime`, `endTime`, `queryType`, `queryParams[]`, `pageNumber`, `pageSize`. Cada item tem `multiType` indicando a origem (comando da plataforma, temporizada, alarme etc.).

### Alarmes

Páginas oficiais: `docs/reports/alarm-types`, `alarms`, `alarms-active` e `ai-events`, em <https://y.gpstracktech.com/api-docs/>. Todos usam `queryType` 0 (nome) ou 1 (Device ID) e `ids` (IDs de tipo de alarme) **obrigatório**.

#### `GET /alarm/getAlarmType`

Parâmetro opcional `type`: 0 todos (padrão), 2 ADAS, 3 geral, 4 DMS, 5 BSD. Cada item: `id`, `label`, `value` e `type` (1 vídeo, 2 ADAS, 3 geral, 4 DMS, 5 BSD). Na conta real vieram 169 tipos: 112 gerais (`type` 3), 31 de ADAS, 21 de DMS e 5 de BSD, e nenhum de `type` 1.

#### `POST /alarm/getAlarmInfo`

Alarmes comuns em um intervalo, **sem os ativos**. Corpo: `ids[]`, `queryType`, `queryParams[]`, `startTime`, `endTime` (`yyyy-MM-dd HH:mm:ss`), `pageNumber` (1) e `pageSize` (50). Limite de 5 chamadas por minuto.

Cada item de `data` (tudo texto, `-` é "sem valor"): `deviceName`, `deviceId`, `group`, `alarmType` (nome), `startTime`, `endTime`, `speed` (km/h), `direction`, `mileage` (km), `lonAndLat` (`"lon,lat"`) e `timeOfDuration`. `total` vem no envelope.

**Formato da hora.** A documentação mostra `startTime` no estilo do `Date.toString()` do Java, com o fuso abreviado: `Tue Oct 24 17:36:49 CST 2023`. Na API real, porém, o `getAlarmInfo` e o `recentlyList` devolvem `yyyy-MM-dd HH:mm:ss`, sem fuso, na hora da câmera (ver *Datas e fuso da câmera*). O intervalo `startTime`/`endTime` da consulta também é filtrado na hora da câmera. Confirmado em 2026-12-14 com um alarme real `Power Supply Lost`: o `getAlarmInfo` devolveu `21:21:26` a `21:26:00`, igual ao `devTime` dos pontos com esse alarme no `getTrackList`, e a janela `21:20` a `21:23` o encontrou, enquanto a mesma janela em UTC (`00:20`) e em UTC+8 (`08:20`) não (issue #14).

O cliente lê o formato simples no fuso de `BSJ_DEVICE_UTC_OFFSET`. O estilo do Java nunca apareceu na API real, mas continua aceito por precaução: `UTC`/`GMT` valem zero, `CST` é lido como UTC+8 e qualquer outro fuso vira "sem hora".

#### `POST /alarm/recentlyList`

Alarmes **incluindo os ativos**, só das últimas 24 h (fixo). Mesmos parâmetros do anterior, sem `startTime` e `endTime`, e a mesma resposta (`endTime` `-` é alarme ainda ativo). O limite de chamadas não está documentado; o servidor aplica o mesmo de `getAlarmInfo` por precaução. Usado por `active=true` nas rotas de alertas.

#### `POST /alarm/recentlyAdasList`

Eventos de IA (ADAS, DMS, BSD) com anexos. Mesmos parâmetros do `getAlarmInfo`, 5 chamadas por minuto. Cada item: `alarmId`, `vehicleId`, `deviceId`, `deviceName`, `group`, `alarmType` (número), `alarmName`, `alarmTime` (`yyyy-MM-dd HH:mm:ss`), `mediaType` (2 vídeo, 4 imagem), `aviPath`, `imagePath`, `deviceType`, `duration` (`"0s"`), `driverName`, `speed`, `lon`, `lat` e `data` (texto extra; para os tipos 231 e 337 traz dados de reconhecimento facial). Os caminhos de mídia podem vir vazios; **não confirmei** se são URLs completas ou relativas.

#### Observado na API real

Em 2026-12-12, só leitura, com a câmera offline e sem chip:

- `getAlarmType` devolve 169 tipos (acima).
- `getAlarmInfo` e `recentlyAdasList` em 30 dias respondem HTTP 200 com `{ "code": 200, "data": [], "msg": "No Data", "total": 0 }`. Ou seja, **sem alarmes o `data` vem como lista vazia**, não como erro.
- `recentlyList` sem alarmes responde `{ "code": 200, "data": [], "msg": "No Data", "total": 0 }`, como os outros. Com `ids` vazio, `code` 400 e `msg` `Please select an alarm type`.
- Device ID que não existe na conta: `code` 400, `msg` `device information does not exist`.

### Comandos úteis para a EH80

- `GET /command/wakenDevice`: acordar.
- `GET /command/workModeCodeSet?terminalNo=<ID>&workType=<n>`: modo de trabalho. Disponível só para alguns dispositivos 808. Valores: 1 espera, 2 economia inteligente, 3 economia, 4 bateria ultralonga, 5 economia no ponto residente, 6 localizar já, 7 temporizado, 8 relógio, 9 acordar temporizado, 10 despertador, 11 equilibrado, 12 tempo real. Parâmetros extras: `timeInterval` (modo 7 em segundos, modo 9 em minutos), `clockTime` (modo 8, `hh:mm:ss`), `smartModeParam`. Não confirmado se a EH80 aceita todos.
- `GET /command/backParamSet?terminalNo=<ID>&text=<ligado>,<desligado>`: intervalo, em segundos, do envio periódico da posição (0x0200) com a ignição ligada e desligada. `0` desliga o envio periódico naquele estado. A EH80 envia a cada 30 s nos dois estados. Testado em 2026-12-16: a plataforma aceita o comando, mas a EH80 não responde (`getResult` fica em `WAIT` e termina em `FAIL`/`NoResponse`), embora o `wakenDevice` responda `SUCCESS` no mesmo momento e o intervalo continue em 30 s (#29).
- `GET /command/textDownload?terminalNo=<ID>&text=<comando>`: envia um comando de texto qualquer ao dispositivo. A resposta é igual à dos outros comandos (`successList` com `commandNo`).
- **Intervalo de envio de posição (resposta do suporte da BSJ, 2026-12-16):** comando de texto `*reint#a,b,c*` por `textDownload`, **com os asteriscos** (o suporte avisou depois que sem eles o comando não vale). `a` é o link (1 = TCP1, até 3 links), `b` o intervalo com a ignição ligada e `c` com ela desligada, em segundos, de 3 a 10.800; `0` desliga o envio. Exemplo: `reint#1,30,3600` (30 s ligada, 1 h desligada). O servidor usa esse comando em `report_interval` (#31). **Testado em 2026-12-16 com a EH80 instalada e a ignição desligada:** o `wakenDevice` respondeu `Success` e a plataforma aceitou o `textDownload` (`cmdType` 101), mas o `getResult` ficou em `WAIT` e terminou em `FAIL`/`NoResponse` depois de alguns minutos. A trilha continuou com um ponto a cada 30 s. É o mesmo comportamento do `backParamSet`. Esse primeiro teste foi **sem os asteriscos**.

**Com os asteriscos** (`*reint#1,30,3600*`, enviado às 22:57:42, ignição desligada): o `getResult` também terminou em `FAIL`/`NoResponse`, mas **o envio a cada 30 s parou na hora** (último ponto do ritmo antigo às 22:57:41). Nos 15 minutos seguintes vieram só pontos soltos (23:05:55, 23:06:45, 23:07:10, 23:12:09), alguns talvez provocados pelas consultas de teste. Conclusão provisória: o comando é aplicado mesmo com o `getResult` em falha, ou seja, **o resultado do comando não serve para confirmar o `reint`**; a confirmação tem de vir da trilha. Falta ver, numa janela mais longa, se o ritmo com a ignição desligada fica em 1 h e se com ela ligada volta a 30 s.

**Confirmado na trilha de 2026-12-17** (três saídas com o carro, perto de 07:40, 12:15 e 15:00): com a ignição desligada vem **um ponto a cada 3.600 s** (00:12:09, 01:12:09 … 07:12:09; 08:58:40 … 11:58:40; 15:18:05 … 18:18:05). Com ela ligada o ritmo base é de 30 s, com pontos extras de 1 a 3 s entre eles (provavelmente por mudança de direção). Depois de desligar a ignição chegam alguns pontos com ~5 min de intervalo antes de o ritmo de 1 h começar. O `reint` com asteriscos fica gravado na câmera.
- **Comandos de texto com a câmera em AOV (resposta do suporte da BSJ e teste de 2026-12-16):** com a ignição desligada, um `wakenDevice` com `SUCCESS` não deixa a câmera pronta para comandos de texto: o `textDownload` mandado 5 s depois termina em `FAIL`/`NoResponse` depois de ~4 min. Segundo o suporte, o jeito mais fácil de acordar a EH80 é **abrir o vídeo ao vivo**: se a imagem aparece, a câmera está acordada e aceita comandos de texto enquanto o stream estiver aberto. Teste às 23:43, ignição desligada: `wakenDevice`, ao vivo pelo iframe (a imagem apareceu em ~15 s) e, com o stream aberto, `textDownload` com `*plate#EBW1G75*`. Em menos de 1 minuto o texto sobreposto ao vídeo passou de `EBW1G45.CH1` para `EBW1G75.CH1`, enquanto o `getResult` continuava em `WAIT`. Como no `reint`, o `getResult` não confirma se o comando foi aplicado; a confirmação tem de vir do efeito (vídeo, trilha). Comando de placa: `*plate#<placa>*`, com os asteriscos.
- `GET /command/locationIntervalSet?terminalNo=<ID>&timeInterval=<s>`: **só para o protocolo *wear*** (relógios e rastreadores pessoais, como HW-S8). Não serve para a EH80.
- `GET /command/timezoneSet`: fuso horário.
- `GET /command/propertiesQuery`: pergunta os atributos ao terminal (versão de hardware e firmware, ID, módulo GNSS, entre outros), que chegam em `/command/getResult`.
- `POST /command/dmsParamSet`, `/command/adasParamSet`: parâmetros de alertas de condução. A EH80 declara detecção de humanos e veículos em AOV; **não confirmei** se ela usa esses comandos.

## Configuração da câmera

No Configurator, em *Basic Settings*, o campo **Tcp1** define o servidor para onde a câmera envia os dados (protocolo JT808). Ele precisa apontar para o servidor da plataforma, ou para um servidor próprio.

## Confirmado contra a API real

Em 2026-12-12, com uma chave real e só consultas de leitura:

- `GET /vehicle/getTerminalType` lista 97 modelos. O da câmera é `EH80` (alias `EH80`), com 1 canal, `cameraLine` `[1]` e protocolo 808 (`key: 1`). Use `EH80` em `terminalType` do `addVehicle`.
- `GET /vehicle/getDeviceType` devolve 20 tipos de objeto.
- `GET /group/list` devolve o grupo `DEFAULT_GROUP` em contas novas.
- `POST /monitor/getRealTimeInfo` com uma câmera cadastrada e offline devolve a **última posição conhecida**, com `devTime` antigo. O estado vem como `vehicleState = 0` e `offlineNum = 1`.
- O cliente Rust leu todas essas respostas sem erro de formato.

## Dúvidas em aberto

- Custo da renovação por dispositivo e por ano (`vehicleRecharge` desconta do saldo da conta; a nossa vence em 2027-02-14).
