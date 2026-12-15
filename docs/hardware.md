# EH80: resumo do hardware

Fonte: `docs/vendor-pdfs/The_Datasheet_Of_EH_80_68923cd5ba.pdf` (V1.0.3).

| Item | Valor |
|---|---|
| Tipo | Dashcam AOV (Always-On-Video) |
| SO | Linux |
| IA | NPU de 1,0 TOPS; detecção de humanos e veículos (somente modo AOV) |
| Vídeo | 1 canal, 1080p / 2 MP, H.264 / H.265, lente 3,2 mm, FNO 1.0, FOV D=130,5° H=109,4° V=58,5°, Starlight |
| Áudio | G.711A, microfone embutido, alto-falante 4 Ω / 1,5 W |
| Celular | 4G Cat.1 (bandas EU: B1, B2, B3, B4/66, B5, B7, B8, B20, B28, B38/B41; bandas NA: B2, B4/66, B5, B12, B17, B1, B38, B41) |
| GNSS | GPS / Galileo / BeiDou / GLONASS, precisão < 2,0 m CEP, partida < 30 s |
| LoRa | Opcional, 868 / 915 MHz |
| Alimentação | 9 a 90 V DC |
| Consumo | 130 mA a 12 V (trabalho), 6,5 mA a 12 V (AOV) |
| Bateria | 400 mAh, 3,2 V LiFePO4 |
| Sensor | G-sensor de 3 eixos |
| Entradas | V+ACC, GND, SOS, ADC, DIN_H1 |
| Saída | Fuel- |
| Interfaces | SIM micro, conector de energia, **USB-C de debug**, cartão TF 32 a 512 GB (classe 10 ou superior) |
| Configuração | Air Config Tool / Configurator |
| LEDs | Vermelho = online, verde = armazenamento |
| Temperatura | Operação -20 a +70 °C, armazenamento -40 a +85 °C |
| Dimensões | 96 x 43 x 81 mm, 162 g |
| Certificação | CE |

## Observações práticas (bancada)

- Sem o sinal **ACC** no +12 V a câmera entra em modo AOV (baixo consumo) e desliga a ponte USB-serial. Ligue o ACC ao positivo para configurar pelo USB.
- A ponte USB-serial é um **FTDI FT4232H** (`VID_0403&PID_6011`), que expõe 4 portas COM.
- O Configurator mostra, em Device Info: tipo, IMEI, Device ID, tensão, temperatura, versões, contagem de reinícios, estado do GNSS e do GPRS, e o servidor TCP configurado.
- O servidor TCP vem de fábrica apontando para um endereço de terceiros. Troque em *Basic Settings* antes de ligar a câmera numa rede real.

## Chip e APN

Testado em 2026-12-14 com um chip M2M da Datatem (operadora Claro, portal BR Captura).

- O APN que funcionou foi **`inlog.claro.com.br`**, com usuário `datatem` e senha `datatem`. No folheto da Datatem, esse APN aparece como "banda larga" da Claro.
- Antes disso, com `iot.datatem.com.br` (o APN M2M do folheto) e com `m2m.brcap.com.br` (o APN que o portal mostra para a linha), a câmera registrava na rede mas não tinha tráfego de dados. Não sabemos se esses APNs funcionariam com o reboot do próximo item.
- **Depois de trocar o APN, reinicie a câmera.** Só salvar não bastou: a conexão só subiu depois de reiniciar.
- Diagnóstico em *GPRS Info*, no Configurator:
  - CREG/CGREG "Registered" significa que o chip está na rede.
  - Se o campo **PDP** mostra "Phone and SMS status", a sessão de dados não abriu, então não há IP.
  - A bolinha do **Tcp1** acende quando a conexão com o servidor está aberta.
- No portal da Datatem, em *Conectividade*, dá para filtrar pelo ICCID e ver o último start, o IP e os bytes trafegados. Se a linha aparece "Conectado" mas com 0 bytes, a sessão abriu e nada trafegou.
- Para confirmar na plataforma, use `POST /monitor/getRealTimeInfo`: com `onlineNum` 1 e `devTime` recente, a câmera está online.
