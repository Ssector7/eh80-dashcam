# EH80 Camera

Software em Rust para integrar com a câmera **EH80** (dashcam AOV com 4G Cat.1, GNSS e 1 canal de vídeo 1080p), consumindo os dados pela API da plataforma BSJ (`y.gpstracktech.com`).

## Status

- [x] Câmera conectada ao PC e reconhecida pelo Configurator v0.0.104
- [x] Driver FTDI instalado (ver [docs/driver-setup.md](docs/driver-setup.md))
- [x] Documentação reunida
- [ ] SIM com dados e registro na rede 4G
- [ ] Câmera cadastrada na plataforma
- [ ] Cliente Rust da API (dispositivos, localização, histórico)
- [ ] Vídeo ao vivo e playback

## Documentação

| Arquivo | Conteúdo |
|---|---|
| [docs/hardware.md](docs/hardware.md) | Resumo do datasheet do EH80 |
| [docs/driver-setup.md](docs/driver-setup.md) | Driver FTDI FT4232H no Windows 11 (Integridade de memória) |
| [docs/platform-api.md](docs/platform-api.md) | API REST da plataforma, autenticação e endpoints |
| [docs/architecture.md](docs/architecture.md) | Caminhos de integração e stack Rust sugerida |
| [docs/protocols/](docs/protocols) | Texto extraído dos PDFs do fabricante (JT808, JT1078, segurança proativa, datasheet) |
| [docs/vendor-pdfs/](docs/vendor-pdfs) | PDFs originais do fabricante |

Os PDFs são material do fabricante. Mantenha o repositório **privado**.

## Segredos

A chave da API da plataforma dá controle total sobre a conta. Ela nunca vai para o repositório. Use variável de ambiente (`BSJ_API_KEY`) ou um arquivo `.env`, que está no `.gitignore`.

## Links

- Documentação da API: https://y.gpstracktech.com/api-docs/index.html
- Plataforma: https://y.gpstracktech.com
