# Marble Arena Rust

Juego 3D de plataformas con canicas. Completa circuitos originales, recoge todas las estrellas y mejora tu tiempo. Puedes entrenar en solitario o compartir circuito con hasta siete amigos en una contrarreloj simultánea. Cada jugador empieza su propio cronómetro al moverse.

## Jugar

Descarga el ZIP de Windows x64 desde la [última versión publicada](https://github.com/Framerr/Marble-Arena-Rust/releases/latest). Descomprímelo y abre `marble-arena-rust.exe`. Las compilaciones de desarrollo para Windows están en [GitHub Actions](https://github.com/Framerr/Marble-Arena-Rust/actions/workflows/build.yml).

| Control | Acción |
| --- | --- |
| WASD o flechas | Rodar |
| Espacio | Saltar |
| Mayús | Frenar |
| R | Volver al último punto de control o empezar otra vuelta tras llegar a la meta en solitario |
| Mayús + R | Reiniciar el circuito desde el principio en entrenamiento y Clásica |
| C | Alternar entre la cámara fija y la manual |
| Mover el ratón | Orbitar alrededor de la canica en cámara manual |
| Rueda | Acercar o alejar la cámara manual |
| Tab | Mostrar u ocultar el resto de la clasificación en ventanas estrechas |
| Re Pág / Av Pág | Desplazar la clasificación cuando no caben todas las filas |
| F11 / Alt+Enter | Alternar ventana y pantalla completa |
| Esc | Volver al menú |

Puedes elegir la cámara desde el menú antes de jugar. En modo manual, el juego captura y oculta el cursor mientras conduces. C lo libera al volver a cámara fija. Los menús y la votación recuperan el cursor. En modo manual, WASD y las flechas se orientan según el giro de la cámara. Las flechas naranjas aceleran al avanzar. Si caes, conservas las estrellas y el tiempo sigue contando. Cada canica recoge sus propias estrellas. La flecha sobre tu canica orienta hacia la estrella pendiente más cercana. Un aviso breve indica si reapareciste tras una caída o si solicitaste el regreso al punto de control. En red, todas las canicas parten de la misma línea. Cada canica entra en los choques al iniciar su cronómetro. Las canicas en carrera se empujan suavemente en Clásica y rebotan con más fuerza en Tres vidas.

En los menús y la votación puedes usar las flechas y **Enter**. En **Ajustes**, el movimiento reducido elimina los adornos animados y conserva las señales fijas y el sonido.

En **Ajustes**, **Pantalla** alterna entre ventana redimensionable y pantalla completa sin bordes. El cambio se aplica al momento. Al volver al modo ventana se recuperan su tamaño y su posición cuando el sistema de ventanas lo permite. **VSync** se aplica al volver a abrir el juego. Ambas preferencias se guardan.

**Límite de FPS** ofrece 30, 60, 120, 144, 240 o sin límite. Una instalación nueva empieza a 60 FPS con VSync desactivado. Con VSync activado el selector queda bloqueado y se conserva la última elección. El límite afecta al dibujo y la simulación sigue usando 120 pasos por segundo.

## Circuitos

| Circuito | Dificultad | Reto principal |
| --- | --- | --- |
| Jardines elevados | Iniciación | Salto de práctica y curvas enlazadas |
| Cañón de cobalto | Intermedio | Dos saltos largos y una bajada rápida |
| Acueducto bifurcado | Iniciación | Puente seguro a la izquierda o atajo con salto a la derecha |
| Cornisa de cristal | Intermedio | Curvas estrechas con cambios de pendiente |
| Forja suspendida | Avanzado | Caída controlada y salto al segundo rellano |
| Observatorio cenital | Avanzado | Viaducto estrecho y el salto más largo |

En entrenamiento, cada circuito guarda por separado tu mejor tiempo y su fantasma. La vuelta muestra el parcial del primer punto de control y lo compara con el de tu mejor tiempo cuando está disponible. Puedes ocultar el fantasma con **G**. Los efectos de sonido se activan según lo que ocurra durante la carrera en cualquier circuito. Pulsa **Mayús+R** para reintentar desde la salida o **R** tras llegar a meta.

## Jugar en red

1. El anfitrión elige circuito y pulsa **Crear partida**.
2. Comparte con los amigos la IPv4 de su equipo en la LAN, la IPv4 de Tailscale o la IPv4 que muestra Radmin VPN.
3. Los invitados escriben o pegan esa dirección con Ctrl+V y pulsan **Unirse por IP**. El puerto predeterminado es TCP 40727 y también se puede escribir `IP:40727`.

Puedes usar Ctrl+A en el campo de dirección para seleccionar su contenido antes de pegar otra IP. Todos deben usar la misma versión del juego. El anfitrión debe permitir TCP 40727 en el cortafuegos para la red que esté usando. En Tailscale, los invitados deben poder alcanzar el equipo anfitrión. En Radmin VPN, deben estar en la misma red virtual. El juego admite conexiones directas por IPv4 y nombres que resuelvan a IPv4.

- [Conexión entre dispositivos en Tailscale](https://tailscale.com/docs/how-to/connect-to-devices)
- [Ayuda de Radmin VPN](https://www.radmin-vpn.com/help/)

### Modos de juego

Al crear una sala eliges el circuito inicial y el modo. En **Clásica** puedes reaparecer sin límite. En **Tres vidas** empiezas cada circuito con tres vidas. Una caída o pulsar R para volver al punto de control gasta una. Al perder la última vida pasas a espectador y puedes votar. Esa carrera queda sin tiempo. Las canicas activas pueden chocar en los dos modos.

### Votar el siguiente circuito

El selector aparece cuando terminas tu vuelta o te quedas sin vidas, y puedes votar mientras los demás siguen jugando. Pulsa **Espectar** para minimizar la votación y seguir la cámara de otra canica. **Ver votación** abre de nuevo el selector. Cuando llega a meta la mitad de la sala o más, los jugadores que siguen en pista tienen hasta 25 segundos para llegar a meta. La votación final dura hasta 8 segundos y se abre en cuanto todos han llegado a meta, se han quedado sin vidas o vence ese margen. El mapa cambia al instante en cuanto ha votado toda la sala. En caso de empate, la elección sigue el orden de los circuitos a partir del siguiente al actual.

## Desarrollo

Con Rust estable:

```sh
cargo run --release --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

En Linux, la ventana requiere una sesión gráfica X11 o Wayland con XWayland y OpenGL disponible.

- `src/course.rs` define los circuitos y sus plataformas.
- `src/game.rs` aplica los controles y las reglas de carrera a 120 Hz.
- `src/physics.rs` detecta el contacto de la canica con las caras y aristas visibles de las plataformas.
- `src/round.rs` gestiona los plazos, los votos y el cambio de circuito.
- `src/net.rs` implementa la conexión TCP y sincroniza el estado desde el anfitrión a 30 Hz.
- `src/view.rs` dibuja la geometría, sigue las canicas y muestra los tiempos con [Macroquad](https://docs.rs/macroquad/0.4.16/macroquad/).
- `src/camera.rs` gestiona la cámara fija y la órbita manual.
- `src/menu.rs` gestiona la selección de circuito y el acceso a partidas.
- `src/main.rs` gestiona los controles y las sesiones.

Proyecto independiente inspirado en los retos de plataformas de Marble Arena 2. La geometría, los circuitos y la presentación se han creado para esta versión.
