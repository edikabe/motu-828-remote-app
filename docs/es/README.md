# 828-remote — control remoto en red para MOTU 828

**Idiomas:** [English](../../README.md) · [Français](../fr/README.md) · Español · [Deutsch](../de/README.md)

<p align="center">
  <img src="https://cdn-data.motu.com/django_prod/filer_public/47/c7/47c7aa30-d21f-4d4f-954f-8c663ecf3644/828-hero-on-black-bkgnd2.jpg" width="800" alt="Interfaz de audio MOTU 828">
</p>
<p align="center"><sub>Imagen oficial del producto: <a href="https://motu.com/en-us/products/828/">página del producto MOTU 828</a></sub></p>

## Descripción

Este proyecto tiene como objetivo desarrollar un control remoto para la MOTU 828 reciente (modelo de 2024, no el modelo antiguo). El objetivo a largo plazo es controlar la interfaz de audio a través de una red.

<p align="center">
  <img src="../terminal.webp" width="680" alt="828 Remote en la terminal: PHONES #2 a −18 dB, medidores estéreo activos y silencio desactivado">
</p>

## Cómo funciona 828 Remote

Ejecuta `828-remote` para controlar la 828 desde la terminal o `828-remote serve` para que el [controlador 3D local](https://github.com/edikabe/motu-828-physical-remote) pueda enviar órdenes y recibir los cambios de configuración. Ambos modos se comunican con CueMix 5. El servidor solo escucha en `127.0.0.1:8280`.

```mermaid
flowchart LR
    ui["Controlador 3D local"] <--> relay["Intermediario Node.js"]
    relay <-->|WebSocket| api
    clients["Clientes API locales"] <-->|REST / WebSocket| api
    subgraph remote["828 Remote · Rust"]
        tui["Terminal"]
        api["serve"]
    end
    tui <--> cue["CueMix 5"]
    api <--> cue
    cue <--> motu["MOTU 828"]
```

## Agradecimientos

Muchas gracias al proyecto comunitario [CueMix-Bridge](https://github.com/RadekPilich/CueMix-Bridge), cuyo código proporcionó información valiosa sobre el protocolo de CueMix y el formato de los mensajes. CueMix-Bridge no es oficial y MOTU no documenta ni garantiza este protocolo. Consulta las [notas del protocolo de CueMix 5](cuemix-protocol.md) para conocer los detalles técnicos y las limitaciones.

## Primer paso: prototipo local en Rust

El programa **828-remote** se conecta al WebSocket de CueMix 5. El paquete Cargo se llama `remote-828` porque Rust no permite que los nombres de paquete comiencen con un número. Sin comando, abre un carrusel Ratatui compacto y centrado para MONITORING, PHONES #1, PHONES #2 y los pares LINE OUT 3-4, 5-6, 7-8 y 9-10 (volumen y, para 3-4, silencio), con una pantalla LCD y un indicador de dB con arco cian inspirado en el dial de salida del panel frontal de la 828. El arco representa el ajuste de volumen; un vúmetro estéreo vertical centrado sustituye las pestañas de entrada/salida sin uso y muestra los niveles en tiempo real en una escala dB no lineal provisional (−∞, −48, −24, −12, 0), con más espacio visual intencionado para los niveles altos; el estado depende de la salida seleccionada. ←/→ selecciona la salida; ↑/↓ ajusta su volumen, `m` alterna el mute de la salida seleccionada cuando se conoce su estado, y `o` alterna MONITORING entre mono y estéreo. Al mantener ↑/↓, la repetición del terminal ajusta cada 250 ms y acelera a pasos de 2/3/5 dB tras 1/3/5 segundos; Mayús+↑/↓ ajusta 3 dB. Pulsa `q` o Esc para salir. La aplicación recuerda el último panel seleccionado y lo restaura al próximo inicio; el primer inicio selecciona MONITORING. Si CueMix aún no ha comunicado el estado inicial de una salida, la interfaz muestra `— dB` o `?`; los ajustes de volumen y las alternancias de mute esperan un estado conocido, mientras que `mute`/`unmute` son comandos forzados explícitos.

Pulsa `t` para abrir el selector de temas. ↑/↓ permite previsualizar MOTU Midnight, Dracula, Nord, Gruvbox Dark y Tokyo Night en toda la interfaz; Intro guarda la selección (`theme = "nord"`) en `~/.config/remote-828.toml`, y Esc cancela.

El usuario confirmó empíricamente la correspondencia `dB = -trim` para MONITOR. El usuario confirmó los ID trim HP1 `1388000f`/`1388000b` y HP2 `1388000d`/`13880009`, así como la escritura de ambos parámetros para cada salida. La conversión a dB de auriculares sigue siendo provisional.

```sh
mise install
mise run build
mise run control --
mise run control -- interactive
mise run control -- trace
mise run control -- trace --events
```

## Traza del protocolo en directo

Ejecuta `mise run control -- trace` para conectarte como cliente WebSocket pasivo. La traza no escribe parámetros CueMix ni se interpone entre CueMix y su servicio. De forma predeterminada imprime todos los frames binarios recibidos en hexadecimal; `--raw` selecciona explícitamente esta vista. Para una vista en directo más limpia, ejecuta `mise run control -- trace --events`: muestra candidatos a eventos de parámetros de cinco bytes (`ID de 4 bytes + valor de 1 byte`), etiqueta los ID conocidos y conserva los ID desconocidos. En este modo se ocultan los frames de otras longitudes. Es una heurística basada en los frames observados, no una especificación oficial de MOTU; usa el modo raw para inspeccionarlo todo.

En esta 828, dos clics en el mute de Headphones #1 produjeron estos eventos de estado de cinco bytes:

```text
04 04 00 0a 01
04 04 00 0a 00
```

El usuario también capturó estos eventos al alternar el mute de Headphones #2:

```text
04 04 00 0c 01
04 04 00 0c 00
```

Esto confirma el ID de mute HP1 `0404000a` y los valores de estado observados en esta unidad. El programa sigue ese estado y puede enviar escrituras, aunque aún falta probar su efecto en el hardware. El usuario también capturó el ID de mute HP2 `0404000c` con valores `01` y después `00`, coincidiendo con el mapping `HP2 MUTE` de CueMix-Bridge; la aplicación también sigue ese estado. Por ejemplo, la vista filtrada identifica `0404000a` como `PHONES #1 MUTE` e imprime su valor en bruto, pero también conserva los eventos de cinco bytes no reconocidos para descubrir nuevos ID:

```text
RX EVENT PHONES #1 MUTE [0404000a] = 0x01
RX EVENT PHONES #2 MUTE [0404000c] = 0x01
```

El usuario confirmó los ID de trim Headphones #1 `1388000f`/`1388000b` y Headphones #2 `1388000d`/`13880009`, así como la escritura de ambos parámetros para cada salida. El usuario confirma que HP1 no tiene control mono; por ahora no se conoce ningún mapping mono HP2. Aún falta probar en el hardware el efecto de las escrituras de mute HP2 desde la aplicación. El usuario confirmó el ID MONITOR MONO `139a0000`, pero su efecto/polaridad física y el ID de mute MONITOR `139b0000` aún no están verificados. Los comandos puntuales `mute`/`unmute` y `toggle-mono` siguen dirigiéndose a MONITOR; también están disponibles `up` y `down`.

El número de serie de ejemplo (`828E0000XX`) es ficticio; reemplázalo por el tuyo con `--serial` o `MOTU_SERIAL`. De forma predeterminada, la aplicación usa `127.0.0.1:1281`:

```sh
mise run control -- --host 192.168.1.20 --port 1281 --serial 828E0000XX interactive
mise run control -- --host 127.0.0.1 --port 1281 --serial 828E0000XX up
mise run control -- mute
mise run control -- unmute
mise run control -- toggle-mono
```

La configuración también se puede proporcionar mediante variables de entorno:

```sh
export MOTU_HOST=127.0.0.1
export MOTU_PORT=1281
export MOTU_SERIAL=828E0000XX
mise run control -- up
```

Sustituye el número ficticio por el tuyo. `MOTU_HOST`, `MOTU_PORT` y `MOTU_SERIAL` se usan salvo que la opción CLI correspondiente los sobrescriba. Como alternativa, `MOTU_WS_URL='ws://127.0.0.1:1281/828E0000XX'` reemplaza la URL completa, incluidas las opciones de conexión CLI. Para ver la ayuda, ejecuta `mise run control -- --help`.

El control MONITOR y los comandos `up` / `down` han sido confirmados como funcionales por el usuario en su 828. Los demás parámetros de CueMix todavía no se han validado. Consulta las [notas sobre el protocolo de comunicación de CueMix 5](cuemix-protocol.md).

## Objetivo a largo plazo

Construir un control remoto físico con componentes como:

- un ESP32;
- potenciómetros y botones;
- una carcasa diseñada para impresión 3D (PLA u otro material).

## Documentación

- [Arquitectura y responsabilidades de los componentes](architecture.md)
- [Protocolo de comunicación con CueMix 5](cuemix-protocol.md)
- [Notas sobre el protocolo de red](network-protocol.md)
- [Issues del proyecto](https://github.com/edikabe/828-remote/issues)

Las especificaciones y decisiones del proyecto se documentarán en archivos Markdown a medida que avance el proyecto.
