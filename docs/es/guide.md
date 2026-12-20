# Controles y diagnóstico

[828 Remote](README.md) · [Servidor y API (FR)](../fr/server.md)

←/→ selecciona la salida; ↑/↓ ajusta su volumen, `m` alterna el mute de la salida seleccionada cuando se conoce su estado, y `o` alterna MONITORING entre mono y estéreo. Al mantener ↑/↓, la repetición del terminal ajusta cada 250 ms y acelera a pasos de 2/3/5 dB tras 1/3/5 segundos; Mayús+↑/↓ ajusta 3 dB. Pulsa `q` o Esc para salir. La aplicación recuerda el último panel seleccionado y lo restaura al próximo inicio; el primer inicio selecciona MONITORING. Si CueMix aún no ha comunicado el estado inicial de una salida, la interfaz muestra `— dB` o `?`; los ajustes de volumen y las alternancias de mute esperan un estado conocido, mientras que `mute`/`unmute` son comandos forzados explícitos.

El vúmetro estéreo estima el nivel tras la atenuación en MONITORING y ambos auriculares. Solo PHONES #2 está calibrado. La escala lineal empieza en −60 dB. Las teclas `-` y `+` ajustan el límite entre −40 y 0 dB (valor inicial: 0 dB). Los últimos 18 dB se muestran en naranja y los últimos 6 en rojo. `/ws/meters` transmite actividad relativa de 0 a 100, no dB.

Pulsa `t` para abrir el selector de temas. ↑/↓ permite previsualizar MOTU Midnight, Dracula, Nord, Gruvbox Dark y Tokyo Night en toda la interfaz; Intro guarda la selección (`theme = "nord"`) en `~/.config/remote-828.toml`, y Esc cancela.

El usuario confirmó empíricamente la correspondencia `dB = -trim` para MONITOR. El usuario confirmó los ID trim HP1 `1388000f`/`1388000b` y HP2 `1388000d`/`13880009`, así como la escritura de ambos parámetros para cada salida. La conversión a dB de auriculares sigue siendo provisional.

```sh
mise install
mise run build
mise run app:launch --
mise run app:launch -- interactive
mise run app:launch -- trace
mise run app:launch -- trace --events
```

## Traza del protocolo en directo

Ejecuta `mise run app:launch -- trace` para conectarte como cliente WebSocket pasivo. La traza no escribe parámetros CueMix ni se interpone entre CueMix y su servicio. De forma predeterminada imprime todos los frames binarios recibidos en hexadecimal; `--raw` selecciona explícitamente esta vista. Para una vista en directo más limpia, ejecuta `mise run app:launch -- trace --events`: muestra candidatos a eventos de parámetros de cinco bytes (`ID de 4 bytes + valor de 1 byte`), etiqueta los ID conocidos y conserva los ID desconocidos. En este modo se ocultan los frames de otras longitudes. Es una heurística basada en los frames observados, no una especificación oficial de MOTU; usa el modo raw para inspeccionarlo todo.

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

El usuario confirmó los ID de trim Headphones #1 `1388000f`/`1388000b` y Headphones #2 `1388000d`/`13880009`, así como la escritura de ambos parámetros para cada salida. El usuario confirma que HP1 no tiene control mono; por ahora no se conoce ningún mapping mono HP2. Aún falta probar en el hardware el efecto de las escrituras de mute HP2 desde la aplicación. El usuario confirmó el ID MONITOR MONO `139a0000`, pero su efecto/polaridad física y el ID de mute MONITOR `139b0000` aún no están verificados. Los comandos `up`, `down`, `mute`, `unmute` y `toggle-mute` aceptan `--output`. Los comandos mono controlan MONITORING.

El número de serie de ejemplo (`828E0000XX`) es ficticio; reemplázalo por el tuyo con `--serial` o `MOTU_SERIAL`. De forma predeterminada, la aplicación usa `127.0.0.1:1281`:

```sh
mise run app:launch -- --host 192.168.1.20 --port 1281 --serial 828E0000XX interactive
mise run app:launch -- --host 127.0.0.1 --port 1281 --serial 828E0000XX up
mise run app:launch -- mute
mise run app:launch -- unmute
mise run app:launch -- toggle-mono
```

La configuración también se puede proporcionar mediante variables de entorno:

```sh
export MOTU_HOST=127.0.0.1
export MOTU_PORT=1281
export MOTU_SERIAL=828E0000XX
mise run app:launch -- up
```

Sustituye el número ficticio por el tuyo. `MOTU_HOST`, `MOTU_PORT` y `MOTU_SERIAL` se usan salvo que la opción CLI correspondiente los sobrescriba. Como alternativa, `MOTU_WS_URL='ws://127.0.0.1:1281/828E0000XX'` reemplaza la URL completa, incluidas las opciones de conexión CLI. Para ver la ayuda, ejecuta `mise run app:launch -- --help`.

El control MONITOR y los comandos `up` / `down` han sido confirmados como funcionales por el usuario en su 828. Los demás parámetros de CueMix todavía no se han validado. Consulta las [notas sobre el protocolo de comunicación de CueMix 5](cuemix-protocol.md).
