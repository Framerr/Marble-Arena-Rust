use crate::{
    course::COURSES,
    game::{DriveInput, MAX_PLAYERS, Marble, Racer},
};
use macroquad::math::vec3;
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

pub const PORT: u16 = 40727;
const VERSION: u8 = 3;
const TIMEOUT: Duration = Duration::from_secs(8);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const HEARTBEAT: Duration = Duration::from_millis(250);
const IO_BOUND: usize = 4096;
const RACER_SIZE: usize = 22;

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Protocolo de partida incompatible",
    )
}

struct Wire {
    stream: TcpStream,
    incoming: Vec<u8>,
    outgoing: Vec<u8>,
    last_received: Instant,
}

impl Wire {
    fn new(stream: TcpStream) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        stream.set_nodelay(true)?;
        Ok(Self {
            stream,
            incoming: Vec::new(),
            outgoing: Vec::new(),
            last_received: Instant::now(),
        })
    }

    fn send(&mut self, packet: &[u8]) -> io::Result<()> {
        if self.outgoing.len() + packet.len() + 2 > IO_BOUND {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.outgoing
            .extend_from_slice(&(packet.len() as u16).to_le_bytes());
        self.outgoing.extend_from_slice(packet);
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.outgoing.is_empty() {
            match self.stream.write(&self.outgoing) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(written) => {
                    self.outgoing.drain(..written);
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn receive(&mut self, mut handle: impl FnMut(&[u8]) -> io::Result<()>) -> io::Result<()> {
        let mut bytes = [0; 1024];
        match self.stream.read(&mut bytes) {
            Ok(0) => return Err(io::ErrorKind::ConnectionReset.into()),
            Ok(read) => {
                self.incoming.extend_from_slice(&bytes[..read]);
                self.last_received = Instant::now();
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(error),
        }
        if self.last_received.elapsed() > TIMEOUT {
            return Err(io::ErrorKind::TimedOut.into());
        }

        let mut parsed = 0;
        while let [low, high, rest @ ..] = &self.incoming[parsed..] {
            let length = usize::from(u16::from_le_bytes([*low, *high]));
            if length == 0 || length > 1 + MAX_PLAYERS * RACER_SIZE {
                return Err(invalid());
            }
            if rest.len() < length {
                break;
            }
            handle(&rest[..length])?;
            parsed += 2 + length;
        }
        self.incoming.drain(..parsed);
        Ok(())
    }
}

struct Peer {
    wire: Wire,
    marble: Marble,
    input: DriveInput,
    pulses: u8,
    ready: bool,
}

pub struct Host {
    listener: TcpListener,
    course: usize,
    peers: Vec<Peer>,
    local: Marble,
    ticks: u32,
}

impl Host {
    pub fn bind(course: usize) -> io::Result<Self> {
        Self::listen(course, SocketAddr::from(([0, 0, 0, 0], PORT)))
    }

    fn listen(course: usize, address: SocketAddr) -> io::Result<Self> {
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            course,
            peers: Vec::new(),
            local: Marble::new(1, &COURSES[course]),
            ticks: 0,
        })
    }

    pub fn racers(&self) -> impl Iterator<Item = Racer> + '_ {
        std::iter::once(self.local.racer).chain(
            self.peers
                .iter()
                .filter(|peer| peer.ready)
                .map(|peer| peer.marble.racer),
        )
    }

    pub fn poll(&mut self) -> io::Result<()> {
        for _ in 0..MAX_PLAYERS {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    let Some(id) = (2..=MAX_PLAYERS as u8)
                        .find(|id| self.peers.iter().all(|peer| peer.marble.racer.id != *id))
                    else {
                        continue;
                    };
                    if let Ok(wire) = Wire::new(stream) {
                        self.peers.push(Peer {
                            wire,
                            marble: Marble::new(id, &COURSES[self.course]),
                            input: DriveInput::default(),
                            pulses: 0,
                            ready: false,
                        });
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
        }
        self.peers.retain_mut(|peer| {
            let id = peer.marble.racer.id;
            let was_ready = peer.ready;
            let result = peer.wire.receive(|packet| {
                match packet {
                    [b'J', VERSION] if !peer.ready => peer.ready = true,
                    [b'I', buttons, low, high] if peer.ready => {
                        peer.pulses |= buttons
                            & !peer.input.buttons
                            & (crate::game::JUMP | crate::game::RESET | crate::game::RESTART);
                        peer.input = DriveInput {
                            buttons: *buttons,
                            heading: i16::from_le_bytes([*low, *high]),
                        };
                    }
                    _ => return Err(invalid()),
                }
                Ok(())
            });
            result.is_ok()
                && (was_ready
                    || !peer.ready
                    || peer
                        .wire
                        .send(&[b'W', VERSION, id, self.course as u8])
                        .is_ok())
                && peer.wire.flush().is_ok()
        });
        Ok(())
    }

    pub fn step(&mut self, input: DriveInput) {
        let course = &COURSES[self.course];
        self.local.step(course, input);
        for peer in &mut self.peers {
            if peer.ready {
                peer.marble.step(
                    course,
                    DriveInput {
                        buttons: peer.input.buttons | std::mem::take(&mut peer.pulses),
                        ..peer.input
                    },
                );
            }
        }
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks.is_multiple_of(4) {
            let mut packet = vec![b'S'];
            for racer in self.racers() {
                encode_racer(&mut packet, racer);
            }
            self.peers
                .retain_mut(|peer| !peer.ready || peer.wire.send(&packet).is_ok());
        }
    }
}

pub struct Guest {
    wire: Wire,
    pub identity: Option<(u8, usize)>,
    pub racers: Vec<Racer>,
    last_sent: Instant,
    last_input: DriveInput,
}

impl Guest {
    pub fn connect(address: &str) -> io::Result<Self> {
        let address = address.trim();
        let explicit_port = address.rsplit_once(':').is_some();
        let address = if explicit_port {
            address.to_owned()
        } else {
            format!("{address}:{PORT}")
        };
        let mut candidates = address.to_socket_addrs()?.filter(SocketAddr::is_ipv4);
        let target = candidates.next().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::AddrNotAvailable,
                "Introduce una dirección IPv4 o un nombre con IPv4",
            )
        })?;
        let mut wire = Wire::new(TcpStream::connect_timeout(&target, CONNECT_TIMEOUT)?)?;
        wire.send(&[b'J', VERSION])?;
        wire.flush()?;
        Ok(Self {
            wire,
            identity: None,
            racers: Vec::new(),
            last_sent: Instant::now(),
            last_input: DriveInput::default(),
        })
    }

    pub fn poll(&mut self, input: DriveInput) -> io::Result<()> {
        if input != self.last_input || self.last_sent.elapsed() >= HEARTBEAT {
            let [low, high] = input.heading.to_le_bytes();
            self.wire.send(&[b'I', input.buttons, low, high])?;
            self.last_input = input;
            self.last_sent = Instant::now();
        }
        self.wire.flush()?;
        self.wire.receive(|packet| {
            match packet {
                [b'W', VERSION, id, course]
                    if self.identity.is_none()
                        && (2..=MAX_PLAYERS as u8).contains(id)
                        && usize::from(*course) < COURSES.len() =>
                {
                    self.identity = Some((*id, usize::from(*course)));
                }
                [b'S', payload @ ..] if self.identity.is_some() => {
                    let (id, _) = self.identity.ok_or_else(invalid)?;
                    let racers = decode_racers(payload)?;
                    if !racers.iter().any(|racer| racer.id == id) {
                        return Err(invalid());
                    }
                    self.racers = racers;
                }
                _ => return Err(invalid()),
            }
            Ok(())
        })
    }
}

fn encode_racer(packet: &mut Vec<u8>, racer: Racer) {
    packet.push(racer.id);
    for value in racer.position.to_array() {
        packet.extend_from_slice(&value.to_le_bytes());
    }
    packet.extend_from_slice(&racer.stars.to_le_bytes());
    packet.extend_from_slice(&racer.ticks.to_le_bytes());
    packet.push(u8::from(racer.finished));
    packet.extend_from_slice(&racer.respawns.to_le_bytes());
}

fn decode_racers(payload: &[u8]) -> io::Result<Vec<Racer>> {
    if payload.is_empty() || !payload.len().is_multiple_of(RACER_SIZE) {
        return Err(invalid());
    }
    let mut ids = 0_u16;
    payload
        .as_chunks::<RACER_SIZE>()
        .0
        .iter()
        .map(|record| {
            let id = record[0];
            let float = |start: usize| {
                let bytes = record[start..start + 4]
                    .try_into()
                    .expect("fixed protocol record");
                f32::from_le_bytes(bytes)
            };
            let position = vec3(float(1), float(5), float(9));
            if id == 0
                || usize::from(id) > MAX_PLAYERS
                || ids & (1 << id) != 0
                || !position.is_finite()
                || position.abs().max_element() > 1024.
                || record[19] > 1
            {
                return Err(invalid());
            }
            ids |= 1 << id;
            Ok(Racer {
                id,
                position,
                stars: u16::from_le_bytes([record[13], record[14]]),
                ticks: u32::from_le_bytes([record[15], record[16], record[17], record[18]]),
                finished: record[19] != 0,
                respawns: u16::from_le_bytes([record[20], record[21]]),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::FORWARD;

    #[test]
    fn tap_between_host_ticks_still_jumps_on_the_selected_course() -> io::Result<()> {
        let course = 4;
        let mut host = Host::listen(course, SocketAddr::from(([127, 0, 0, 1], 0)))?;
        let mut guest = Guest::connect(&host.listener.local_addr()?.to_string())?;
        let deadline = Instant::now() + CONNECT_TIMEOUT;
        let id = loop {
            host.poll()?;
            guest.poll(0.into())?;
            if let Some((id, selected)) = guest.identity {
                assert_eq!(selected, course);
                break id;
            }
            assert!(
                Instant::now() < deadline,
                "el invitado no terminó de entrar"
            );
            std::thread::sleep(Duration::from_millis(2));
        };
        guest.poll(crate::game::JUMP.into())?;
        guest.poll(0.into())?;
        while Instant::now() < deadline {
            host.poll()?;
            let peer = &host.peers[0];
            if peer.pulses & crate::game::JUMP != 0 && peer.input.buttons == 0 {
                host.step(0.into());
                let racer = host.racers().find(|racer| racer.id == id).unwrap();
                assert!(racer.position.y > COURSES[course].start().y + crate::physics::RADIUS);
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("el anfitrión perdió la pulsación breve");
    }

    #[test]
    fn loopback_synchronizes_camera_relative_movement_for_two_guests() -> io::Result<()> {
        let course = COURSES.len() - 1;
        let mut host = Host::listen(course, SocketAddr::from(([127, 0, 0, 1], 0)))?;
        let address = host.listener.local_addr()?.to_string();
        let mut first = Guest::connect(&address)?;
        let mut second = Guest::connect(&address)?;
        let deadline = Instant::now() + CONNECT_TIMEOUT;
        while Instant::now() < deadline {
            first.poll(DriveInput {
                buttons: FORWARD,
                heading: i16::MAX / 2,
            })?;
            second.poll(0.into())?;
            host.poll()?;
            for _ in 0..4 {
                host.step(0.into());
            }
            if let (Some((first_id, first_course)), Some((second_id, second_course))) =
                (first.identity, second.identity)
            {
                assert_eq!(first_course, course);
                assert_eq!(second_course, course);
                assert_ne!(first_id, second_id);
                if let Some(moving) = second.racers.iter().find(|racer| racer.id == first_id)
                    && moving.position.x < -0.5
                {
                    assert_eq!(second.racers.len(), 3);
                    assert!((moving.position.z - COURSES[course].start().z).abs() < 0.02);
                    drop(first);
                    while Instant::now() < deadline {
                        host.poll()?;
                        if host.racers().all(|racer| racer.id != first_id) {
                            return Ok(());
                        }
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    panic!("el anfitrión no retiró la canica desconectada");
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("los clientes no recibieron el movimiento del anfitrión");
    }
}
