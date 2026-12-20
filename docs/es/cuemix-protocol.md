# Protocolo de comunicación con el daemon de CueMix 5

## Alcance

`828-remote` no se comunica directamente con la MOTU 828. Se conecta al servicio WebSocket local (daemon) que utiliza CueMix 5, que después transmite los ajustes a la interfaz. El endpoint del prototipo tiene la forma `ws://127.0.0.1:1281/<número-de-serie>`; el número de serie es un parámetro de enrutamiento, no un secreto de autenticación.

MOTU documenta el control de la 828 con CueMix 5 a través de la red local, pero no publica una especificación para este WebSocket local ni para sus tramas binarias. El endpoint de loopback no demuestra que un cliente remoto pueda acceder al servicio. Por tanto, el prototipo debe ejecutarse en el ordenador donde funciona CueMix 5; el uso de un host remoto aún debe verificarse.

## Mensajes observados

Los mensajes binarios observados usan un ID de parámetro de cuatro bytes. Una escritura sencilla tiene esta forma:

```text
[ID de parámetro (4 bytes)] [00] [tamaño del payload (1 byte)] [valor]
```

Para el trim MONITOR, el prototipo envía un valor de un byte:

```text
13 93 00 00 00 01 <trim>
```

Los eventos de parámetros reconocidos por el programa tienen cinco bytes: el ID de cuatro bytes seguido de un valor de un byte. Este formato se ha observado e implementado para los parámetros usados por el prototipo; no es una gramática general publicada oficialmente por MOTU.

## Tramas de vumetro relativo de las salidas

Tres capturas aisladas de la 828 del usuario mostraron tramas binarias de 132 bytes que comienzan por `17 70`. Al dejar activa una sola ruta de salida, estos pares de bytes variaban con el audio mientras que los otros pares de salida permanecían en `ff ff`:

| Salida | Posiciones de byte de la trama (desde 0) |
|---|---|
| MONITOR, izquierda/derecha | 80–81 |
| Headphones #1, izquierda/derecha | 90–91 |
| Headphones #2, izquierda/derecha | 92–93 |

Se observó `ff ff` cuando un par no tenía señal activa; la aplicación muestra entonces el medidor vacío. Los bytes 4–5 también variaban en las tres capturas, pero no se asignan a ninguna salida. Para bytes distintos de `ff`, cuanto menor es el valor bruto, más larga es la barra. La interfaz convierte primero el byte bruto en un porcentaje relativo lineal y estima provisionalmente `dB = porcentaje − 100`, según la observación del usuario de que una lectura del 75 % correspondía a −25 dB en CueMix. Después sitúa esa estimación en una escala no lineal inspirada en la captura, dando deliberadamente más espacio a los niveles altos: 0 % (−∞), 18 % (−48 dB), 54 % (−24 dB), 78 % (−12 dB), 100 % (0 dB). Esta representación visual es aproximada y no es una especificación oficial de MOTU. La disposición de esta trama es una observación del usuario, no una especificación oficial de MOTU.

## Parámetros utilizados actualmente

| Parámetro | ID | Codificación / estado | Validación |
|---|---|---|---|
| Trim MONITOR | `13930000` | Valor de 1 byte, limitado a 0–100; un trim más bajo produce un nivel más alto | El usuario confirmó su funcionamiento en su 828 |
| MONITOR mono/estéreo | `139a0000` | Valor binario observado en el evento; solo se permite alternar cuando se conoce el estado | ID confirmado por el usuario; la polaridad y el efecto físico aún deben verificarse |
| Mute MONITOR | `139b0000` | Valor binario observado en el evento; solo se permite alternar cuando se conoce el estado | El ID, la polaridad y el efecto físico aún deben verificarse |
| Trim Headphones #1 | `1388000f`, `1388000b` | Mapping confirmado por el usuario a partir de los dos ID `PHONES 1` de CueMix-Bridge; se escriben ambos ID con el mismo trim 0–100 | El usuario confirma que ambos ID y la escritura de los dos parámetros funcionan en su 828; la conversión a dB sigue siendo provisional |
| Mute Headphones #1 | `0404000a` | Estado binario 0/1; escribe este ID seguido de `00 01` y 0/1 solo cuando se conoce el estado; CueMix-Bridge lo llama `HP1 MUTE` (`type: 1`) | La traza del usuario capturó `01` y luego `00` durante dos cambios de mute en CueMix; falta probar el efecto de las escrituras desde el programa |
| Trim Headphones #2 | `1388000d`, `13880009` | Mapping confirmado por el usuario a partir de los dos ID `PHONES 2` de CueMix-Bridge; se escriben ambos ID con el mismo trim 0–100 | El usuario confirma que ambos ID y la escritura de los dos parámetros funcionan en su 828; la conversión a dB sigue siendo provisional |
| Mute Headphones #2 | `0404000c` | Estado binario 0/1; escribe este ID seguido de `00 01` y 0/1 solo cuando se conoce el estado | La traza del usuario capturó `01` y después `00` al alternar el mute HP2; falta probar las escrituras desde la aplicación |
| Mono/estéreo Headphones #2 | — | No se encontró un mapping en la configuración CueMix 5 de CueMix-Bridge examinada; la interfaz muestra `N/A` y no envía comandos | No se ha confirmado que el control no exista en el hardware |
| Faders `PHONES MIXES` | `03f801cc`, `03f80224` | CueMix-Bridge los etiqueta `16A-IN HEADPHONES`; son parámetros fader de alta resolución de 8 bytes, no botones mute | Estas entradas no identifican un ID de mute alternativo |
| Mono/estéreo Headphones #1 | — | El usuario confirma que esta salida no tiene control mono; la interfaz muestra `N/A` y no envía comandos | Confirmado por el usuario; CueMix-Bridge tampoco incluye un mapping mono HP1 |

## Capturar eventos de parámetros desconocidos

Ejecuta `mise run app:launch -- trace` con CueMix 5 abierto para imprimir pasivamente todos los frames binarios recibidos en hexadecimal; no escribe parámetros CueMix. Para una vista filtrada, usa `mise run app:launch -- trace --events`: muestra cada frame de cinco bytes como candidato a evento de parámetro (`ID de 4 bytes + valor de 1 byte`), etiqueta los ID conocidos y conserva los ID desconocidos. Se ocultan los frames de otras longitudes; es una heurística basada en el tráfico observado, no una especificación oficial de MOTU. Usa `trace --raw` (o `trace` sin opciones) para inspeccionar todos los frames. Por ejemplo, dos clics en el mute de Headphones #1 emitieron `04 04 00 0a 01` y `04 04 00 0a 00` en la 828 del usuario. Trace no es un proxy transparente y no puede ver tráfico que CueMix no difunda a clientes conectados; si falta un evento buscado, puede hacer falta un proxy o una captura en la ruta real entre CueMix y el servicio.

El programa muestra `dB = -trim`. El usuario verificó empíricamente esta relación para MONITOR en CueMix 5; no es una conversión oficial publicada por MOTU. CueMix-Bridge asigna dos ID de trim a cada uno de `PHONES 1` y `PHONES 2`, pero no documenta la relación entre ellos ni confirma que la conversión dB de MONITOR se aplique a las salidas de auriculares; sus lecturas son provisionales.

Los IDs, codificadores y decodificadores están centralizados en `src/protocol.rs`. Las intenciones de control se definen por separado en `src/command.rs`, sin IDs ni bytes CueMix.

## Límites y precauciones

- MOTU no documenta oficialmente el WebSocket ni el formato binario; pueden cambiar y no se garantiza la compatibilidad entre versiones de CueMix 5 o modelos MOTU.
- La existencia de un servicio local no implica que sea accesible por la red. No expongas directamente este WebSocket a Internet ni a una red no confiable.
- Aquí no se especifican el descubrimiento, la autenticación, los permisos, la negociación de versiones ni una consulta general del estado inicial.
- Los cambios de Mute y MONO requieren un estado conocido; el programa no lo adivina. La traza del usuario capturó el ID de mute Headphones #1 `0404000a`; el programa ahora puede seguir su estado y escribir ese ID, pero aún falta probar la escritura desde la aplicación en la 828.
- La sección `PHONES MIXES` de CueMix-Bridge lista `03f801cc` y `03f80224` como faders `16A-IN HEADPHONES`, no como controles mute. No se encontró otro ID de mute HP1 en el mapping CueMix 5 inspeccionado.
- El usuario confirma que Headphones #1 no tiene control mono; el programa lo marca como no disponible en vez de reutilizar el ID mono de MONITOR. No se encontró un mapping mono HP2 en CueMix-Bridge; esto no demuestra que dicho control no exista en el dispositivo.
- El usuario confirmó los ID trim HP1 `1388000f`/`1388000b` y HP2 `1388000d`/`13880009`, así como la escritura de ambos ID para cada salida. No son una API oficial de MOTU; la conversión a dB de auriculares sigue siendo provisional.
- Los ID mute HP1 `0404000a` y HP2 `0404000c` se capturaron en la traza; las escrituras mute desde la aplicación aún no se han probado en el hardware.
- El soporte oficial del control de red mediante CueMix 5 no garantiza el soporte de la API WebSocket local que utiliza este prototipo.

## Referencia comunitaria

- [Mapping CueMix 5 de CueMix-Bridge](https://github.com/RadekPilich/CueMix-Bridge/blob/a8cfa1ae8bac13f0043e082a4f0f04c53dc1df3e/config/config-cuemix5.js)

## Referencias oficiales

- [Página de producto de MOTU 828](https://motu.com/en-us/products/828/)
- [Especificaciones de MOTU 828](https://motu.com/en-us/products/828/specs/)
- [Guía de inicio y descargas de MOTU 828](https://motu.com/en-us/products/828/getting-started/)
