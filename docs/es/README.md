# 828 Remote — MOTU 828 (2024)

**Idiomas:** [English](../../README.md) · [Français](../fr/README.md) · Español · [Deutsch](../de/README.md)

828 Remote controla las ocho salidas de la MOTU 828 (2024) mediante CueMix 5. Funciona en dos modos:

- **Modo cliente** (`cargo run`): una interfaz de terminal que se comunica directamente con CueMix 5.
- **Modo servidor** (`cargo run -- serve`): un servidor local REST y WebSocket que permite a otros programas, como el [controlador 3D](https://github.com/edikabe/motu-828-physical-remote), enviar órdenes y recibir los cambios.

<p align="center">
  <img src="../terminal.webp" width="680" alt="828 Remote en la terminal: PHONES #2 a −18 dB, medidores estéreo activos y silencio desactivado">
</p>

## Inicio rápido

Con Rust instalado, abre CueMix 5. Desde la raíz del repositorio, sustituye el número ficticio por el de tu 828.

```sh
export MOTU_SERIAL=828E0000XX
cargo run
```

Empieza a bajo volumen y sin los auriculares puestos. **← →** cambian de salida, **↑ ↓** ajustan el volumen, **M** silencia y **O** activa el mono en MONITORING. **− / +** ajustan el límite del vúmetro sin cambiar el sonido.

## Cómo funciona 828 Remote

Para conectar el [controlador 3D local](https://github.com/edikabe/motu-828-physical-remote), usa `cargo run -- serve`. El servidor no requiere autenticación y debe permanecer en `127.0.0.1:8280`. En macOS, `mise run server:install` inicia el servidor ahora y al iniciar sesión. [Guía de launchd (EN)](../en/server.md#launchd).

Para un Stream Deck de 15 teclas, instala [MOTU 828 Studio](https://github.com/edikabe/motu-828-streamdeck-remote). El complemento se conecta directamente al servidor local. [Notas de la versión (EN)](../../CHANGELOG.md).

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

## Tareas pendientes

- Decodificar los vúmetros de MAIN OUT 1–2 y de las cuatro parejas LINE OUT de 3–4 a 9–10. Solo MONITORING y ambos auriculares proporcionan niveles. La ausencia de datos no indica silencio.
- Calibrar MONITORING y PHONES #1 como PHONES #2. Comprobar MUTE en la interfaz para los pares 1–2, 5–6, 7–8 y 9–10.

## Documentación

- [Controles y diagnóstico](guide.md) · [Servidor y API (FR)](../fr/server.md)
- [Arquitectura y responsabilidades de los componentes](architecture.md)
- [Protocolo de comunicación con CueMix 5](cuemix-protocol.md)
- [Notas sobre el protocolo de red](network-protocol.md)
- [Issues del proyecto](https://github.com/edikabe/motu-828-remote-app/issues)

Muchas gracias al proyecto comunitario [CueMix-Bridge](https://github.com/RadekPilich/CueMix-Bridge), cuyo código proporcionó información valiosa sobre el protocolo de CueMix y el formato de los mensajes. CueMix-Bridge no es oficial y MOTU no documenta ni garantiza este protocolo. Consulta las [notas del protocolo de CueMix 5](cuemix-protocol.md) para conocer los detalles técnicos y las limitaciones.
