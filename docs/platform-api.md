# API da plataforma (BSJ Monitor API)

Documentação oficial: https://y.gpstracktech.com/api-docs/index.html

> Este arquivo resume só o que já foi lido: introdução, autenticação e *Add Device*. Os demais endpoints (localização, trajetória, vídeo, relatórios) ainda precisam ser lidos e anotados aqui.

## Endereços

| Uso | URL |
|---|---|
| API REST | `https://y.gpstracktech.com/api` |
| Vídeo (página de demo) | `https://y.gpstracktech.com/#/videoapi/demo` |

Exemplo: o endpoint `/vehicle/getVehicleList` fica em `https://y.gpstracktech.com/api/vehicle/getVehicleList`.

## Formato

- UTF-8, JSON, `Content-Type: application/json`.
- Datas em UTC: `yyyy-MM-dd HH:mm:ss`.

## Cabeçalhos obrigatórios

| Cabeçalho | Valor |
|---|---|
| `key` | chave da API do usuário (segredo) |
| `version` | `1.0` |
| `Accept-Language` | `en`, `pt`, `es`, `zh_CN`, `fr`, `de` e outros |

## Resposta

```json
{ "code": 200, "data": {}, "msg": "Success", "total": null, "extend": null }
```

| `code` | Significado |
|---|---|
| 200 | Sucesso |
| 400 | Parâmetro inválido |
| 401 | Sem permissão |
| 500 | Falha no servidor |
| 503 | Requisições demais (use retry com backoff) |
| 504 | Chave ausente ou inválida |
| 505 | Timeout |

## Autenticação

A chave de API é gerada na plataforma, com conta principal: *Monitor > Account > Edit > API Key*. É preciso informar o IP de origem. **A chave dá controle total** sobre usuários, organizações e dispositivos da conta. Nunca a coloque no repositório.

## Módulos

- Gerenciamento de dispositivos: adicionar, modificar, excluir, consultar, listar por grupo ou usuário, modelos, tipos de objeto, transferir, renovar.
- Grupos e usuários.
- Localização e trajetória: posição em tempo real e histórico.
- Áudio e vídeo: ao vivo, playback e interfone.
- Relatórios: alarmes, trajetos, estacionamentos, multimídia.

## Add Device: `POST /vehicle/addVehicle`

| Campo | Tipo | Obrig. | Observação |
|---|---|---|---|
| `groupId` | number | sim | Pegar na API de grupos |
| `plate` | string | sim | Nome do dispositivo |
| `vehicleType` | number | sim | De *Get Object Types* |
| `terminalNo` | string | sim | Device ID. Protocolo 1 (808): 11, 12 ou 20 dígitos. Protocolos 2 a 6: 15 dígitos |
| `terminalType` | string | sim | De *Get Device Models* |
| `cameraNum` | number | sim | 0 se não for dispositivo de vídeo |
| `protocol` | number | sim | 1=808, 2=GT06, 3=V3, 4=WEAR, 5=Teltonika, 6=JIMI |
| `plateColor` | string | sim | Cor da placa |
| `sim` | string | não | Número do SIM |
| `serviceCode` | string | não | Senha de login do app |
| `Description` | string | não | |
| `frameNo` | string | não | VIN, único no sistema |

Campos de motorista (`driverName`, `driverCard` etc.) estão marcados como em desuso.

```bash
curl -X POST "https://y.gpstracktech.com/api/vehicle/addVehicle" \
  -H "key: $BSJ_API_KEY" \
  -H "version: 1.0" \
  -H "Accept-Language: en" \
  -H "Content-Type: application/json" \
  -d '{"groupId":1,"plate":"eh80","vehicleType":1,"terminalNo":"<DEVICE_ID>","terminalType":"<MODELO>","cameraNum":1,"protocol":1,"plateColor":"yellow"}'
```

Resposta de sucesso traz `vehicleId`, `groupId`, `terminalNo`, `cameraLine`, `createTime` e outros. Erro de exemplo: `{ "code": 400, "msg": "Device name already exists" }`.

## Configuração da câmera

No Configurator, em *Basic Settings*, o campo **Tcp1** define o servidor para onde a câmera envia os dados (protocolo JT808). Ele precisa apontar para o servidor da plataforma, ou para um servidor próprio. O valor de fábrica da unidade testada apontava para outro endereço.
