# Marble Arena Rust

Juego 3D de plataformas con canicas. Completa circuitos originales, recoge todas las estrellas y mejora tu tiempo. Puedes entrenar en solitario o compartir circuito con hasta siete amigos en una contrarreloj simultánea. Cada jugador empieza su propio cronómetro al moverse.

## Jugar

En GitHub, entra en [Actions](https://github.com/Framerr/Marble-Arena-Rust/actions/workflows/build.yml), abre una ejecución completada y descarga el artefacto `Marble-Arena-Rust-Windows-x64`. Descomprime el ZIP y abre `marble-arena-rust.exe`.

| Control | Acción |
| --- | --- |
| WASD o flechas | Rodar |
| Espacio | Saltar |
| Mayús | Frenar |
| R | Volver al último punto de control o empezar otra vuelta tras llegar a la meta |
| Mayús + R | Reiniciar el circuito desde el principio |
| Esc | Volver al menú |

Las flechas naranjas aceleran al avanzar. Si caes, conservas las estrellas y el tiempo sigue contando. Cada canica recoge sus propias estrellas y las demás canicas pueden atravesarla.

## Jugar en red

1. El anfitrión elige circuito y pulsa **Crear partida**.
2. Comparte con los amigos la IPv4 de su equipo en la LAN, la IPv4 de Tailscale o la IPv4 que muestra Radmin VPN.
3. Los invitados escriben esa dirección en el juego y pulsan **Unirse por IP**. El puerto predeterminado es TCP 40727 y también se puede escribir `IP:40727`.

Todos deben usar la misma versión. El anfitrión debe permitir TCP 40727 en el cortafuegos para la red que esté usando. En Tailscale, los invitados deben poder alcanzar el equipo anfitrión. En Radmin VPN, deben estar en la misma red virtual. El juego admite conexiones directas por IPv4 y nombres que resuelvan a IPv4.

- [Conexión entre dispositivos en Tailscale](https://tailscale.com/docs/how-to/connect-to-devices)
- [Ayuda de Radmin VPN](https://www.radmin-vpn.com/help/)

## Desarrollo

Con Rust estable:

```sh
cargo run --release --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

En Linux, la ventana requiere una sesión gráfica X11 o Wayland con XWayland y OpenGL disponible.

- `src/game.rs` define los circuitos y la simulación fija a 120 Hz.
- `src/net.rs` implementa la conexión TCP y sincroniza el estado desde el anfitrión a 30 Hz.
- `src/view.rs` dibuja la geometría, sigue las canicas y muestra los tiempos con [Macroquad](https://docs.rs/macroquad/0.4.16/macroquad/).
- `src/main.rs` gestiona el menú, los controles y las sesiones.

Proyecto independiente inspirado en los retos de plataformas de Marble Arena 2. La geometría, los circuitos y la presentación se han creado para esta versión.
