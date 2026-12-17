# Comandos de texto da EH80

Resumo da lista oficial da BSJ para a versão de parâmetros `CD170001`, que é a da nossa EH80 (*Param Version* no Configurator). Lista completa, com exemplos de resposta: <https://y.gpstracktech.com/#/loginv2/help/ProtocolDocument?protocol=CD170001> (aberta sem login, lida em 2026-12-17).

## Como mandar

**Decisão (2026-12-17, #33):** a configuração da câmera (`reint`, `plate`, APN, vídeo, alarmes) é feita **na instalação, pelo Configurator com AirConfig**, onde a resposta aparece na hora e não gasta dados do chip. Pela plataforma, os comandos de texto ficam como recurso eventual: com a câmera dormindo só são aplicados com o vídeo ao vivo aberto, e a plataforma nunca devolve a resposta, então o servidor não reenvia nem confirma, e o resultado `failed` dele não quer dizer que o comando falhou. Confirme pelo efeito (trilha, vídeo) ou pelo `*getinfo#...*` no Configurator.

- **Sempre entre asteriscos:** `*comando#parâmetros*`. Sem eles a câmera ignora o comando.
- **Pela plataforma:** `GET /command/textDownload?terminalNo=<ID>&text=<comando>`. Com a câmera dormindo (AOV), abra antes o vídeo ao vivo (`docs/platform-api.md`). O `getResult` não confirma se o comando foi aplicado.
- **Pelo Configurator**, na aba *Debug&Logs*, campo *Send* (USB ou AirConfig). Não gasta dados do chip (`docs/hardware.md`).
- **Por SMS**, só a partir dos números de administrador (`ProNum`).
- Um comando por vez. No WhatsApp, coloque o comando entre crases: os asteriscos viram negrito e somem.

## Consultas (`getinfo`)

O `getinfo` aceita a palavra em minúsculas ou como `getInfo`.

| Comando | Devolve |
|---|---|
| `*getinfo#system*` | Versões, tempo ligado (`runT`), reinícios (`rebootT`), temperatura, tensão, fuso, Device ID |
| `*getinfo#param*` | Parâmetros configuráveis: fuso, APN, TCP1 a TCP3, velocidade máxima e outros |
| `*getinfo#gprs*` | Rede: sinal, operadora, ICCID, APN, links TCP online/offline |
| `*getinfo#gnss*` | GPS: fix, satélites, sistemas, SNR |
| `*getinfo#diyKV*` | Entradas (ACC, SOS), cartão, câmeras e gravação |
| `*getinfo#aov*` | Configuração do AOV |
| `*getinfo#video*` | Taxas, codificação e marca d'água do vídeo |
| `*getinfo#fDisk*` | Progresso da formatação do cartão |
| `*getinfo#<palavra>*` | Um parâmetro só, como `TCP1`, `APN` ou `GMT` |

As respostas das consultas aparecem no Configurator, mas **não voltam pela plataforma**: em 2026-12-17, com a câmera acordada pelo vídeo ao vivo, `*getinfo#param*` por `textDownload` ficou em `WAIT` no `getResult`, sem `resultResponse`, por mais de 1 minuto. O relatório *Command issuance* da plataforma também não guarda a resposta: todos os comandos de texto aparecem como "No response from the terminal", com a linha *Text* vazia, inclusive os que a câmera aplicou (`plate`, `reint`). As horas desse relatório estão no fuso da China (UTC+8). Para conferir um comando mandado pela plataforma, continue usando o efeito (trilha, vídeo) (#33).

## Configuração

| Comando | Exemplo | Para que serve |
|---|---|---|
| `*reint#a,b,c*` | `*reint#1,30,3600*` | Intervalo de envio de posição. `a` link TCP (1 a 3), `b` intervalo padrão e `c` intervalo **parado** (*static*), em segundos (3 a 10.800; `0` desliga). Vários links com `+`: `*reint#1,20,20+2,20,20*`. Na prática, o `c` vale com a ignição desligada (`docs/hardware.md`) |
| `*plate#a*` | `*plate#EBW1G75*` | Placa mostrada no vídeo |
| `*TCP1#a,b*` | `*TCP1#y.gpstracktech.com,7788*` | Servidor do link 1 (IP ou domínio e porta). `TCP2` e `TCP3` para os outros links |
| `*APN#a,b,c*` | `*APN#inlog.claro.com.br,usuario,senha*` | APN do chip: nome, usuário e senha |
| `*GMT#a*` | `*GMT#-3:00*` | Fuso horário |
| `*DEVID#a*` | | Troca o Device ID (não muda o número de série). Cuidado: a câmera some do cadastro da plataforma |
| `*overSpeed#a,b*` | `*overSpeed#120,3*` | Alarme de velocidade: km/h (até 255, `0` desliga) e tempo de detecção (5 a 300 s) |
| `*lowV#a*` | `*lowV#11*` | Alarme de tensão baixa, em V (`0` desliga) |
| `*harshA#a*`, `*harshB#a*` | `*harshA#3*` | Aceleração e frenagem bruscas, em m/s² (padrões 3 e 4) |
| `*sharpT#...*` | | Curva brusca: aceleração, ângulo e velocidade |
| `*shakeWake#a,b*` | `*shakeWake#on,300*` | Acordar por vibração: `on`/`off` e limiar em mg (300 a 8.000) |
| `*sdt#a*` | `*sdt#300*` | Quanto tempo a câmera continua gravando depois de desligar a ignição, antes do AOV (60 a 65.535 s). É o *Recording delay* do Configurator. Mais tempo gasta mais bateria |
| `*mileage#a*` | `*mileage#10*` | Hodômetro, em km |
| `*ProNum#a,b,c*` | | Até 3 números de administrador para comandos por SMS |
| `*fotaid#a*` | | Conta (e-mail) do portal de atualização de firmware |

## AOV

| Comando | Exemplo | Para que serve |
|---|---|---|
| `*aovFunc#a,b,c,d*` | `*aovFunc#1,LOW,1,LOW*` | Detecção de pessoas e de veículos: liga (`1`)/desliga (`0`) e sensibilidade |
| `*osdShow#a,b*` | `*osdShow#1,1*` | Moldura na imagem em volta de pessoas e veículos |
| `*aovDetFreq#a*` | `*aovDetFreq#1*` | A cada quantos segundos o AOV captura um quadro (1 a 5) |
| `*aovEvMark#a*` | `*aovEvMark#5*` | Minutos sem ninguém até um novo evento poder ser marcado (3 a 60) |

## Vídeo e áudio

| Comando | Exemplo | Para que serve |
|---|---|---|
| `*videoP#canal,sd,hd*` | `*videoP#CH1,256,2048*` | Taxa do stream secundário (SD) e principal (HD), em kbps. O nosso está em 512/2048. Exige reiniciar |
| `*vEncode#a*` | `*vEncode#H265*` | Codificação: `H264` ou `H265`. Exige reiniciar |
| `*osdDate#a*`, `*osdSU#a*` | `*osdDate#DDMMYY*` | Formato da data e unidade de velocidade na marca d'água |
| `*audioIn#a*` | `*audioIn#1*` | Captação de áudio (`1` liga). A nossa já está ligada (#25) |
| `*audioOut#a,b*` | | Volume dos avisos e do intercomunicador (0 a 8) |
| `*cameraPic#a*` | `*cameraPic#1*` | Imagem de uma câmera para conferir o ângulo de instalação |

## Manutenção (cuidado)

| Comando | Efeito |
|---|---|
| `*restart#*` | Reinicia a câmera |
| `*restore#*` | Volta às configurações de fábrica: perde APN, servidor e intervalos |
| `*fDisk#a*` | Formata o cartão (`all` ou a letra do disco): apaga as gravações |
| `*oilSW#a*` | Corte de combustível. Não se aplica à nossa instalação |
| `*TCMD#...*`, `*getInfo#TCMD*` | Parâmetros de teste do fabricante |
