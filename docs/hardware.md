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
- **Franquia de 1 GB/mês: quando acaba, a operadora corta os dados** até o próximo ciclo. Não há redução de velocidade nem cobrança de excedente. Sem dados, a câmera fica offline na plataforma: sem posição, alertas, comandos e vídeo. O vídeo é o que mais gasta (ver `docs/server.md`, *Vídeo*, e a issue #22).

## Modo estacionamento (intervalo de envio)

De fábrica, a EH80 manda um ponto a cada 30 s também com a ignição desligada (cerca de 2.900 pontos por dia com o carro parado), o que gasta dados e bateria.

Configuração recomendada: **30 s com a ignição ligada e 1 h com ela desligada**, pelo comando de texto `*reint#1,30,3600*` (com os asteriscos), enviado por `GET /command/textDownload` ou pelo comando `report_interval` do servidor (`docs/server.md`). O `1` é o link TCP1, onde fica a plataforma. Os valores vão de 3 a 10.800 s; `0` desliga o envio naquele estado.

- O `getResult` termina em `FAIL`/`NoResponse` mesmo quando o comando é aplicado. Confirme pela trilha (`getTrackList`): com a ignição desligada, os pontos devem vir espaçados de 3.600 s.
- O `backParamSet` (tela *Return time interval* da plataforma) e o `locationIntervalSet` não funcionam na EH80.
- A configuração fica gravada na câmera. Validado em 2026-12-17 com o carro em uso: pontos de hora em hora parado e a cada 30 s rodando, com alguns pontos extras nas curvas.
- Logo depois de desligar a ignição, chegam 2 ou 3 pontos com ~5 min de intervalo antes de começar o ritmo de 1 h.
- Para mandar comandos de texto com a câmera dormindo, abra antes o vídeo ao vivo (`docs/platform-api.md`).

## Configurator com AirConfig (V0.0.105)

Lido em 2026-12-17 com a câmera instalada, pelo AirConfig (conexão sem cabo, indicada pelo suporte da BSJ para mandar comandos sem abrir o vídeo ao vivo).

- **Debug&Logs** é um console de comandos de texto: o Configurator conversa com a câmera pelos mesmos comandos `*...*` do `textDownload` (`*getinfo:system*`, `*debug#ON,60*`, `*tool#*`) e tem um campo **Send** para mandar comandos à mão, como `*reint#...*` e `*plate#...*`, sem gastar dados do chip (#33).
- A lista de comandos de texto da EH80 fica no link *SMS Info* do rodapé. Resumo em `docs/text-commands.md`.
- **Servidor de dispositivos:** o `getinfo:gprs` mostra o TCP1 em `y.gpstracktech.com`, porta **7788**.
- **AOV Settings:** detecção de pessoas e de veículos (ligadas, sensibilidade baixa), frequência de detecção de 1 s, marcação a cada 5 min e moldura na imagem (OSD). Não tem opção de quando a câmera dorme.
- **Video Settings:**
  - Taxa do stream ao vivo do canal 1: **512 kbps no SD** (secundário) e **2.048 kbps no HD** (principal), ou seja, até ~3,8 e ~15 MB por minuto. A troca exige reiniciar a câmera. Baixar o SD reduz o consumo do vídeo (#22).
  - Codificação H264 (H265 disponível, também exige reinício).
  - **Captação de áudio ligada** (*Audio Collection Settings*), mesmo assim os streams chegam sem áudio (#25). Volume do intercomunicador: 5.
  - **Recording delay: 300 s.** É o tempo que a câmera continua gravando normalmente depois de desligar a ignição, antes de entrar no AOV: os "5 minutos" de que o suporte falou. O Configurator avisa que aumentar esse tempo pode descarregar a bateria.
- **Reinícios:** *Reboot Times* 338 em 2026-12-17 (300 em 2026-12-12). O contador sobe com a câmera em uso (#3).

## Configuração de referência (lida em 2026-12-17)

Respostas de `*getinfo#param*` e `*getinfo#video*` pelo console do Configurator (`docs/text-commands.md`), com a câmera instalada e funcionando. Serve de base para as próximas instalações.

| Parâmetro | Valor | Observação |
|---|---|---|
| `GMT` | `-3:0` | Fuso de Brasília |
| `APN` | `inlog.claro.com.br` | Com usuário e senha (ver *Chip e APN*) |
| `Tcp1` | `y.gpstracktech.com,7788` | `Tcp2` e `Tcp3` vazios |
| `reint` | `1,30,3600` | 30 s rodando, 1 h parado. Confirma o `*reint#1,30,3600*` mandado pela plataforma. Os links 2 e 3 estão em `30,300`, mas não são usados |
| `overSpeed` | `120,10` | Alarme acima de 120 km/h por 10 s |
| `lowV` | `10.0` | Alarme de tensão abaixo de 10 V |
| `harshA`, `harshB`, `sharpT` | `0,3.0`, `0,4.0`, `0,5,15,20,6,80` | O primeiro campo `0` parece indicar alarme desligado (a lista oficial não documenta esse campo) |
| `plate` | `EBW1G75` | |
| `shakeWake` | `off,300` | Acordar por vibração desligado |
| `ProNum` | vazio | Nenhum número autorizado para comandos por SMS |
| `videoP` | `CH1,512,2048` | SD aceita 256, 512 ou 1024 kbps; HD aceita 1024, 2048 ou 4096. Teste de 2026-12-17: com o SD em 256 o ao vivo continuou em ~36 KB/s (~290 kbps), igual ao de 512 numa cena parada, então baixar não economizou dados e o valor voltou para 512 (#22) |
| `vEncode` | `H264` | |
| `audioIn` / `audioOut` | `1` / `5` | Áudio ligado (#25) |
| `sdt` | `300` | 5 min gravando depois de desligar a ignição, antes do AOV |

## Firmware

- Versão instalada: `EH80BSJJTS211V023_260129` (DVR `EH80_customer_20260124143114`).
- Em 2026-12-17 o suporte da BSJ considerou esse firmware **antigo** e recomendou atualizar antes de investigar a foto que não chega à plataforma (#30), com atualização **local pelo cartão**: copiar os dois arquivos extraídos que eles enviam para a raiz do cartão TF, colocar o cartão na câmera e esperar. **LED amarelo:** atualizando. **LED verde:** concluído.
- Depois de atualizar, confira a configuração com `*getinfo#param*` e `*getinfo#video*` (ver *Configuração de referência*): `reint`, `plate`, APN e servidor precisam continuar iguais.
- Segundo o suporte, os eventos do AOV (pessoa ou veículo detectado) **não enviam** foto nem vídeo sozinhos (#22).
