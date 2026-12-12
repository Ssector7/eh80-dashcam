# Arquitetura e caminhos de integração

## Como os dados chegam

A câmera envia dados por **4G (TCP, protocolo JT808)**. O USB-C é só para configuração. Sem SIM ativo e registro na rede, nada chega a servidor nenhum.

```
EH80 --4G/TCP JT808--> servidor --> seu software
```

## Opção A: servidor da plataforma BSJ (recomendada para começar)

1. Criar conta e gerar a API key.
2. Cadastrar o dispositivo (`/vehicle/addVehicle`, protocolo 1 = 808).
3. Apontar o `Tcp1` da câmera para o servidor da plataforma.
4. Consumir tudo pela API REST: dispositivos, localização, histórico, vídeo e alarmes.

Vantagem: não precisa hospedar nada. Atenção: depende de terceiros, e pode haver custo por dispositivo e renovação anual.

## Opção B: servidor JT808 próprio

Receber a conexão TCP da câmera diretamente. Referência em `docs/protocols/`:

- `JT808_Data_Sending_Protocols.txt`: registro, autenticação, posição.
- `JT1078_Data_Sending_Protocols.txt`: transmissão de áudio e vídeo.
- `JT808_Proactive_Safety_Additional_Information_Protocol.txt`: alarmes ADAS/DSM.

Para testar em casa: túnel (ngrok, cloudflared, tailscale funnel), port forward (cuidado com CGNAT) ou VPS. Também dá para escrever um simulador de câmera JT808 e desenvolver sem hardware.

## Stack Rust sugerida

| Função | Crate |
|---|---|
| HTTP | `reqwest` (`json`, `rustls-tls`) |
| JSON | `serde`, `serde_json` |
| Async | `tokio` |
| Datas | `chrono` |
| Erros | `thiserror` / `anyhow` |
| Servidor JT808 (opção B) | `tokio` + `bytes` / `tokio-util` (codec) |
| Interface (opcional) | `tauri`, `egui` ou `iced` |

Pontos de atenção:

- Modelar o envelope `{ code, data, msg, total, extend }` como `ApiResponse<T>`.
- Tratar 503 com retry e backoff, e 504 como erro de configuração.
- Ler a chave de `BSJ_API_KEY`, nunca do código.
- Vídeo: definir o formato (HLS, FLV ou WebRTC) depois de ler a seção *Audio & Video* da API.

## Próximos passos

1. Ler os endpoints de localização em tempo real e trajetória e completar `platform-api.md`.
2. Cliente Rust mínimo: `get_device` e `realtime_location`.
3. Histórico e alarmes.
4. Vídeo ao vivo.
