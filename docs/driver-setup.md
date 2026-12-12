# Driver USB no Windows 11

A câmera usa um **FTDI FT4232H** (`VID_0403&PID_6011`, aparece como "Quad RS232-HS") com 4 interfaces seriais.

## O que deu errado com o driver que veio no pacote

O `ft232r_usb_uart_driver.zip` do Configurator traz o driver FTDI **2.06.00 (2009)**. Em um Windows 11 com **Integridade de memória (HVCI)** ativada, o `ftdibus.sys` é bloqueado:

- Evento do Code Integrity 3111: "não é compatível com a imposição do hipervisor", status `0xC0000220`.
- Resultado: `USB Serial Converter` com erro 39 (`CM_PROB_DRIVER_FAILED_LOAD`) e nenhuma porta COM.

Não desligue a Integridade de memória só para isso.

## Solução

1. Desinstale o driver antigo (Gerenciador de Dispositivos, *Desinstalar dispositivo*, marcando *Tentar remover o driver deste dispositivo*).
2. Baixe o driver atual em https://ftdichip.com/drivers/d2xx-drivers/ , a versão **x64** (CDM 2.12.36.20 ou superior, certificado WHQL).
3. Atenção à arquitetura: o pacote "for x86" só tem `NTx86` no `.inf` e dá o erro `0xe0000228` ("nenhum driver compatível") no Windows de 64 bits.
4. Instale os 4 *USB Serial Converter* (`FTDIBUS.inf`) e depois os 4 *USB Serial Port* (`FTDIPORT.inf`), apontando para a pasta `Image` do pacote.
5. Confirme as portas em *Portas (COM e LPT)*.

## Verificações por PowerShell

```powershell
# dispositivos FTDI e códigos de erro
Get-CimInstance Win32_PnPEntity | Where-Object { $_.DeviceID -match 'VID_0403' } |
  Select-Object Name, DeviceID, ConfigManagerErrorCode

# portas seriais
Get-CimInstance Win32_SerialPort | Select-Object DeviceID, Name

# bloqueios do Code Integrity
Get-WinEvent -LogName 'Microsoft-Windows-CodeIntegrity/Operational' -MaxEvents 15 |
  Where-Object { $_.Message -match 'ftdi|ftser|ftbus' }
```

## Configurator

Versão testada: **0.0.104** (`Configurator_windows_x86_64_latest`). Instale como administrador. Com o driver correto e o ACC ligado, ele detecta a porta sozinho.
