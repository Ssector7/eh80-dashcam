# Arquitetura

## Objetivo

Um app mobile (e depois web) para ver a câmera EH80 e mandar comandos, com um backend em Rust no meio.

- **Agora (fase 1):** integrar com a **API da plataforma BSJ**.
- **Depois (fase 2):** trocar a plataforma por um **servidor JT808 e JT1078 próprio**, sem reescrever o backend nem o app.

## Visão geral

```
Fase 1
App mobile ──(login da BSJ → token curto)──> Backend Rust (axum, sem banco) ──(chave BSJ)──> Plataforma BSJ ──4G──> EH80
                                              │
                                              └─ permissões (getChildVehicle) ──> Plataforma BSJ
Web (futuro) ───────────────────────────┘

Fase 2
App mobile ──> Backend Rust ──> Servidor JT808/JT1078 próprio <──4G── EH80
```

A câmera envia dados por **4G (TCP, protocolo JT808)**. O USB-C serve só para configuração. Na fase 1 o `Tcp1` da câmera aponta para a plataforma. Na fase 2 ele passa a apontar para o servidor próprio.

## Por que um backend e não o app direto na plataforma

- A chave da API da plataforma dá **controle total** da conta. Dentro de um app ela seria extraída.
- Os limites de taxa são baixos (histórico: 2 chamadas por minuto; alarmes: 5). O backend precisa de cache.
- A plataforma não conhece os seus usuários. Login, permissões e quais câmeras cada pessoa vê ficam no backend.
- A chave nunca sai do servidor. O app recebe só o token temporário de vídeo (5 minutos).

## Fase 1: backend sobre a API da plataforma

Responsabilidades do backend:

- Autenticação própria (usuários, JWT) e controle de acesso por câmera.
- Posição em tempo real, histórico, alarmes e gravações, com cache.
- Comandos: acordar, foto na hora, modo de trabalho, com consulta do resultado por `commandNo`.
- Token temporário de vídeo (`/video/getAvSdkTempTk`) para o SDK no app.
- Notificações push a partir de consulta periódica de alarmes (a documentação não mostra webhooks).

Limitações conhecidas da plataforma:

- Vídeo ao vivo e playback só por iframe (navegador) e pelos SDKs de Android e iOS. Não há stream bruto.
- Os SDKs de Android e iOS ainda não suportam a EH80 (confirmado pela BSJ em 2026-12-14).
- Gravações por FTP vão sempre para o FTP da plataforma.
- Para pedir vídeo com a câmera dormindo (AOV), é preciso acordá-la antes.

## Preparando a fase 2: trocar a origem dos dados sem mexer no resto

O backend não deve chamar a plataforma BSJ de qualquer lugar do código. Toda a comunicação com a câmera passa por uma interface (um `trait` em Rust), e a plataforma é só uma implementação dela:

```
trait CameraProvider {
    posição_atual(device_id)    -> Position
    histórico(device_id, janela) -> Vec<Position>
    alarmes(device_id, janela)  -> Vec<Alarm>
    enviar_comando(device_id, comando) -> CommandId
    resultado_comando(command_id) -> CommandResult
    sessão_de_vídeo(device_id)  -> VideoSession
}

impl CameraProvider for BsjPlatform { ... }     // fase 1
impl CameraProvider for OwnJt808Server { ... } // fase 2
```

Regras para isso funcionar:

- Os tipos do domínio (`Position`, `Alarm`, `Command`) são **próprios**, e não os JSON da plataforma. A tradução fica dentro de `BsjPlatform`.
- O app e a API pública só conhecem os tipos do domínio.
- O vídeo é o ponto que mais muda: na fase 1 é o SDK da plataforma, na fase 2 vira o JT1078 (ver abaixo). Por isso `VideoSession` é abstrato.

## Fase 2: servidor JT808 e JT1078 próprio

Referências em `docs/protocols/`:

- `JT808_Data_Sending_Protocols.txt`: registro, autenticação, posição, comandos.
- `JT1078_Data_Sending_Protocols.txt`: transmissão de áudio e vídeo.
- `JT808_Proactive_Safety_Additional_Information_Protocol.txt`: alarmes ADAS e DMS.

Pontos a decidir antes de começar:

- Receber o vídeo do JT1078 (RTP sobre TCP) e entregar ao app: conversão para HLS ou WebRTC.
- Hospedagem com IP público (VPS), porta TCP aberta e firewall.
- Um simulador de câmera JT808 para desenvolver sem hardware.

Tarefas, quando a fase 1 estiver estável (antes acompanhadas na issue #4, fechada para não poluir a lista; pode virar outro repositório):

- [ ] Servidor TCP JT808: registro, autenticação, heartbeat, posição, comandos e respostas.
- [ ] Alarmes ADAS e DMS (protocolo de segurança proativa).
- [ ] JT1078: receber áudio e vídeo (RTP sobre TCP) e entregar ao app (HLS ou WebRTC).
- [ ] Implementar `CameraProvider` para o servidor próprio, no lugar da plataforma.
- [ ] Simulador de câmera JT808 para desenvolver sem hardware.
- [ ] Hospedagem com IP público (VPS), porta TCP e firewall.
- [ ] Apontar o `Tcp1` da câmera para o servidor próprio: `*TCP1#<host>,<porta>*` pelo Configurator (`docs/text-commands.md`). Hoje é `y.gpstracktech.com,7788`.

Pré-requisito: o backend fala com a câmera só pela interface `CameraProvider`, para a troca não exigir mudança no app.

## Stack Rust

| Função | Crate |
|---|---|
| Servidor HTTP | `axum`, `tower` |
| Async | `tokio` |
| Cliente HTTP (plataforma) | `reqwest` (`json`, `rustls-tls`) |
| JSON | `serde`, `serde_json` |
| Datas | `chrono` |
| Erros | `thiserror`, `anyhow` |
| Banco | nenhum na fase 1; `sqlx` (Postgres) na fase 2 |
| Validação de JWT | `jsonwebtoken` (HS256, RS256, ES256) |
| Logs | `tracing` |
| Fase 2 (JT808) | `tokio`, `bytes`, `tokio-util` (codec) |

Cuidados:

- Modelar o envelope `{ code, data, msg, total, extend }` como `ApiResponse<T>`.
- Tratar 503 com retry e backoff, e 504 como erro de configuração.
- Respeitar os limites de taxa com cache e fila.
- Ler a chave de `BSJ_API_KEY`, nunca do código.

## App mobile

- Mapa com a posição, comandos e alarmes falam só com o backend.
- Vídeo: iframe da plataforma em WebView, com o token temporário do backend. O SDK de Android e iOS não suporta a EH80. Na fase 2, o stream do servidor JT1078 próprio.
- Framework (Flutter, React Native ou nativo) a decidir. O SDK de vídeo deixou de pesar na escolha.

## Ordem de trabalho

1. Cliente da plataforma em Rust (`BsjPlatform`) e os tipos do domínio.
2. Backend `axum` com leitura de posição, comandos e vídeo. Na fase 1 é sem banco: usuários e câmeras vêm da BSJ (ver `docs/server.md`).
3. App mobile mínimo: mapa e posição.
4. Vídeo no app pelo iframe em WebView (o SDK mobile não suporta a EH80).
5. Alarmes e notificações push.
6. Fase 2: servidor JT808 e JT1078.
