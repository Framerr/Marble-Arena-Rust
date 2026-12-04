use crate::{
    camera::CameraSettings,
    course::COURSES,
    game::{DriveInput, MAX_PLAYERS, Marble, RaceMode, Racer, STARTING_LIVES},
    physics::RADIUS,
    round::{NO_VOTE, Phase, Round, RoundView},
};
use macroquad::math::{Vec3, vec3};
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

pub const PORT: u16 = 40727;
const VERSION: u8 = 7;
const TIMEOUT: Duration = Duration::from_secs(8);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const HEARTBEAT: Duration = Duration::from_millis(250);
const IO_BOUND: usize = 4096;
const RACER_SIZE: usize = 35;
const UNLIMITED_LIVES: u8 = u8::MAX;
const ROUND_SIZE: usize = 7 + MAX_PLAYERS;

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
            if length == 0 || length > 1 + ROUND_SIZE + MAX_PLAYERS * RACER_SIZE {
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
    round: Round,
    mode: RaceMode,
    peers: Vec<Peer>,
    local: Marble,
    ticks: u32,
    snapshot: Vec<u8>,
    start_overlaps: [u8; MAX_PLAYERS],
}

impl Host {
    pub fn bind(course: usize, mode: RaceMode) -> io::Result<Self> {
        Self::listen(course, mode, SocketAddr::from(([0, 0, 0, 0], PORT)))
    }

    fn listen(course: usize, mode: RaceMode, address: SocketAddr) -> io::Result<Self> {
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            round: Round::new(course, 0),
            mode,
            peers: Vec::new(),
            local: Marble::multiplayer(1, &COURSES[course], mode),
            ticks: 0,
            snapshot: Vec::new(),
            start_overlaps: [0; MAX_PLAYERS],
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
                        self.round.clear_vote(id);
                        self.peers.push(Peer {
                            wire,
                            marble: Marble::multiplayer(
                                id,
                                &COURSES[self.round.view.course],
                                self.mode,
                            ),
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
                    [b'I', a, b, c, d, buttons, low, high, camera @ ..] if peer.ready => {
                        if u32::from_le_bytes([*a, *b, *c, *d]) != self.round.view.epoch {
                            return Ok(());
                        }
                        peer.marble.racer.camera = decode_camera(camera)?;
                        peer.pulses |= buttons
                            & !peer.input.buttons
                            & (crate::game::JUMP | crate::game::RESET | crate::game::RESTART);
                        peer.input = DriveInput {
                            buttons: *buttons,
                            heading: i16::from_le_bytes([*low, *high]),
                        };
                    }
                    [b'V', a, b, c, d, course] if peer.ready => {
                        self.round.vote(
                            peer.marble.racer,
                            u32::from_le_bytes([*a, *b, *c, *d]),
                            *course,
                        );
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
                        .send(&[b'W', VERSION, id, self.round.view.course as u8])
                        .is_ok())
                && peer.wire.flush().is_ok()
        });
        Ok(())
    }

    pub fn round(&self) -> RoundView {
        self.round.view
    }

    pub fn vote(&mut self, epoch: u32, course: u8) {
        self.round.vote(self.local.racer, epoch, course);
    }

    pub fn set_camera(&mut self, camera: CameraSettings) {
        self.local.racer.camera = camera;
    }

    pub fn credit_elapsed(&mut self, ticks: u32) {
        if ticks != 0 && self.round.view.phase != Phase::Voting {
            self.local.credit_elapsed(ticks);
            for peer in self.peers.iter_mut().filter(|peer| peer.ready) {
                peer.marble.credit_elapsed(ticks);
            }
        }
    }

    pub fn step(&mut self, input: DriveInput) {
        let old_phase = self.round.view.phase;
        if old_phase != Phase::Voting {
            let course = &COURSES[self.round.view.course];
            let mut before = [(Vec3::ZERO, false); MAX_PLAYERS];
            for racer in self.racers() {
                before[usize::from(racer.id - 1)] = (racer.position, racer.ticks == 0);
            }
            if !self.local.racer.retired() {
                self.local.step(course, input);
            }
            for peer in &mut self.peers {
                if peer.ready && !peer.marble.racer.retired() {
                    peer.marble.step(
                        course,
                        DriveInput {
                            buttons: peer.input.buttons | std::mem::take(&mut peer.pulses),
                            ..peer.input
                        },
                    );
                }
            }
            let mut candidates = std::iter::once(&mut self.local)
                .chain(
                    self.peers
                        .iter_mut()
                        .filter(|peer| peer.ready)
                        .map(|peer| &mut peer.marble),
                )
                .filter(|marble| marble.can_collide());
            let mut active: [_; MAX_PLAYERS] = std::array::from_fn(|_| candidates.next());
            let count = active.iter().take_while(|slot| slot.is_some()).count();
            if count >= 2 {
                let active = &mut active[..count];
                for pass in 0..2 {
                    for index in 0..count - 1 {
                        let (left, right) = active.split_at_mut(index + 1);
                        let racer = left[index].as_deref_mut().expect("active slot");
                        for other in right.iter_mut().flatten() {
                            let a = usize::from(racer.racer.id - 1);
                            let b = usize::from(other.racer.id - 1);
                            let bit = 1 << a.max(b);
                            let excluded = &mut self.start_overlaps[a.min(b)];
                            let contact_distance_sq = (2. * RADIUS).powi(2);
                            if pass == 0 {
                                let (from_a, starting_a) = before[a];
                                let (from_b, starting_b) = before[b];
                                if from_a.distance_squared(from_b) >= contact_distance_sq {
                                    *excluded &= !bit;
                                } else if starting_a || starting_b {
                                    // A newly active racer can already be inside another one.
                                    *excluded |= bit;
                                }
                            }
                            if *excluded & bit == 0 {
                                racer.collide(other, course);
                            } else if racer.racer.position.distance_squared(other.racer.position)
                                >= contact_distance_sq
                            {
                                *excluded &= !bit;
                            }
                        }
                    }
                }
            }
        }
        let (connected, retired, finished) =
            self.racers()
                .fold((0, 0, 0), |(connected, retired, finished), racer| {
                    let bit = 1 << (racer.id - 1);
                    (
                        connected | bit,
                        retired | if racer.retired() { bit } else { 0 },
                        finished | if racer.finished { bit } else { 0 },
                    )
                });
        let winner = self
            .round
            .update(connected, retired, finished, Instant::now());
        if let Some(course) = winner {
            self.round = Round::new(course, self.round.view.epoch.wrapping_add(1));
            self.start_overlaps.fill(0);
            self.local = Marble::multiplayer(1, &COURSES[course], self.mode);
            for peer in &mut self.peers {
                peer.marble =
                    Marble::multiplayer(peer.marble.racer.id, &COURSES[course], self.mode);
                peer.input = DriveInput::default();
                peer.pulses = 0;
            }
        }
        self.ticks = self.ticks.wrapping_add(1);
        if (winner.is_some() || old_phase != self.round.view.phase || self.ticks.is_multiple_of(4))
            && self.peers.iter().any(|peer| peer.ready)
        {
            self.snapshot.clear();
            self.snapshot.push(b'S');
            encode_round(&mut self.snapshot, self.round.view);
            encode_racer(&mut self.snapshot, self.local.racer);
            for peer in self.peers.iter().filter(|peer| peer.ready) {
                encode_racer(&mut self.snapshot, peer.marble.racer);
            }
            self.peers
                .retain_mut(|peer| !peer.ready || peer.wire.send(&self.snapshot).is_ok());
        }
    }
}

pub struct Guest {
    wire: Wire,
    pub identity: Option<(u8, usize)>,
    pub racers: Vec<Racer>,
    pub round: Option<RoundView>,
    last_sent: Instant,
    last_input: DriveInput,
    pub camera: CameraSettings,
    last_camera: CameraSettings,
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
            round: None,
            last_sent: Instant::now(),
            last_input: DriveInput::default(),
            camera: CameraSettings::default(),
            last_camera: CameraSettings::default(),
        })
    }

    pub fn vote(&mut self, epoch: u32, course: u8) -> io::Result<()> {
        let [a, b, c, d] = epoch.to_le_bytes();
        self.wire.send(&[b'V', a, b, c, d, course])?;
        self.wire.flush()
    }

    pub fn poll(&mut self, input: DriveInput) -> io::Result<()> {
        if input != self.last_input
            || self.camera != self.last_camera
            || self.last_sent.elapsed() >= HEARTBEAT
        {
            let [low, high] = input.heading.to_le_bytes();
            let [a, b, c, d] = self.round.map_or(0, |round| round.epoch).to_le_bytes();
            let mut packet = vec![b'I', a, b, c, d, input.buttons, low, high];
            encode_camera(&mut packet, self.camera);
            self.wire.send(&packet)?;
            self.last_input = input;
            self.last_camera = self.camera;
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
                    let (round, payload) = decode_round(payload)?;
                    let racers = decode_racers(payload)?;
                    if !racers.iter().any(|racer| racer.id == id) {
                        return Err(invalid());
                    }
                    if self.round.map(|current| current.epoch) != Some(round.epoch) {
                        // Resend the current controls under the new round's epoch.
                        self.last_sent = Instant::now() - HEARTBEAT;
                    }
                    self.identity = Some((id, round.course));
                    self.round = Some(round);
                    self.racers = racers;
                }
                _ => return Err(invalid()),
            }
            Ok(())
        })
    }
}

fn encode_round(packet: &mut Vec<u8>, round: RoundView) {
    packet.extend_from_slice(&round.epoch.to_le_bytes());
    packet.extend_from_slice(&[round.course as u8, round.phase as u8, round.seconds]);
    packet.extend_from_slice(&round.ballots);
}

fn decode_round(payload: &[u8]) -> io::Result<(RoundView, &[u8])> {
    let Some((header, racers)) = payload.split_first_chunk::<ROUND_SIZE>() else {
        return Err(invalid());
    };
    let [a, b, c, d, course, phase, seconds, ballots @ ..] = *header;
    let phase = match phase {
        0 => Phase::Racing,
        1 => Phase::Grace,
        2 => Phase::Voting,
        _ => return Err(invalid()),
    };
    if usize::from(course) >= COURSES.len()
        || seconds > 25
        || ballots
            .iter()
            .any(|&vote| vote != NO_VOTE && usize::from(vote) >= COURSES.len())
    {
        return Err(invalid());
    }
    Ok((
        RoundView {
            epoch: u32::from_le_bytes([a, b, c, d]),
            course: usize::from(course),
            phase,
            seconds,
            ballots,
        },
        racers,
    ))
}

fn encode_camera(packet: &mut Vec<u8>, camera: CameraSettings) {
    let [low, high] = camera.heading.to_le_bytes();
    packet.extend_from_slice(&[
        u8::from(camera.manual),
        low,
        high,
        camera.pitch,
        camera.zoom,
    ]);
}

fn decode_camera(bytes: &[u8]) -> io::Result<CameraSettings> {
    let [manual, low, high, pitch, zoom] = *bytes else {
        return Err(invalid());
    };
    CameraSettings::from_wire(manual, i16::from_le_bytes([low, high]), pitch, zoom)
        .ok_or_else(invalid)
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
    packet.push(racer.lives.unwrap_or(UNLIMITED_LIVES));
    encode_camera(packet, racer.camera);
    packet.extend_from_slice(&racer.effects);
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
                || (record[22] != UNLIMITED_LIVES && record[22] > STARTING_LIVES)
                || (record[22] == 0 && record[19] != 0)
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
                lives: (record[22] != UNLIMITED_LIVES).then_some(record[22]),
                camera: decode_camera(&record[23..28])?,
                effects: record[28..].try_into().expect("fixed effects length"),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::FORWARD;

    #[test]
    fn starting_inside_a_guest_only_delays_that_pairs_contact() -> io::Result<()> {
        let course = &COURSES[0];
        let mut host = Host::listen(0, RaceMode::Classic, SocketAddr::from(([127, 0, 0, 1], 0)))?;
        let address = host.listener.local_addr()?.to_string();
        let _first = Guest::connect(&address)?;
        let _second = Guest::connect(&address)?;
        let deadline = Instant::now() + CONNECT_TIMEOUT;
        while host.peers.iter().filter(|peer| peer.ready).count() != 2 {
            host.poll()?;
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }

        let start = course.start() + Vec3::Y * RADIUS;
        let close = start + Vec3::X * 0.3;
        host.local.racer.position = start;
        host.peers[0].marble.racer.position = close;
        host.peers[0].marble.racer.ticks = 1;
        host.peers[1].marble.racer.position = start - Vec3::X * 2.;
        for _ in 0..3 {
            host.step(FORWARD.into());
            assert_eq!(host.local.racer.position.x, start.x);
            assert_eq!(host.peers[0].marble.racer.position.x, close.x);
        }

        // A third racer can still contact the host during the overlap.
        let third = start - Vec3::X * 0.76;
        host.peers[1].marble.racer.position = third;
        host.peers[1].marble.racer.ticks = 1;
        host.step(FORWARD.into());
        assert!(host.peers[1].marble.racer.position.x < third.x);
        assert_eq!(host.peers[0].marble.racer.position.x, close.x);

        // After separation, the original pair must collide as usual.
        host.peers[1].marble.racer.position = start - Vec3::X * 2.;
        host.peers[0].marble.racer.position = start + Vec3::X * 2.;
        host.step(FORWARD.into());
        let next_contact = host.local.racer.position + Vec3::X * 0.3;
        host.peers[0].marble.racer.position = next_contact;
        host.step(FORWARD.into());
        assert!(host.peers[0].marble.racer.position.x > next_contact.x);
        Ok(())
    }

    #[test]
    fn guest_can_pass_an_idle_host_without_moving_it() -> io::Result<()> {
        let mut host = Host::listen(0, RaceMode::Classic, SocketAddr::from(([127, 0, 0, 1], 0)))?;
        for _ in 0..4 {
            host.step(0.into());
        }
        let initial = host.local.racer.position;
        assert_eq!(host.snapshot.capacity(), 0);

        let mut guest = Guest::connect(&host.listener.local_addr()?.to_string())?;
        let deadline = Instant::now() + CONNECT_TIMEOUT;
        let mut passed = false;
        while !passed {
            host.poll()?;
            for _ in 0..4 {
                host.step(0.into());
                assert_eq!(host.local.racer.position, initial);
                assert_eq!(host.local.racer.ticks, 0);
            }
            host.poll()?;
            let drive = if guest.round.is_some() {
                crate::game::LEFT
            } else {
                0
            };
            guest.poll(drive.into())?;
            if let Some((id, _)) = guest.identity
                && let Some(racer) = guest.racers.iter().find(|racer| racer.id == id)
            {
                passed = racer.position.x < initial.x && racer.ticks > 0;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        let idle = guest.racers.iter().find(|racer| racer.id == 1).unwrap();
        assert_eq!(idle.position, initial);
        assert_eq!(idle.ticks, 0);
        assert!(!host.snapshot.is_empty());
        Ok(())
    }

    #[test]
    fn early_and_final_ballots_change_the_course_for_the_entire_room() -> io::Result<()> {
        let start = 0;
        let next = 4;
        let mut host = Host::listen(
            start,
            RaceMode::Classic,
            SocketAddr::from(([127, 0, 0, 1], 0)),
        )?;
        let mut guest = Guest::connect(&host.listener.local_addr()?.to_string())?;
        let deadline = Instant::now() + CONNECT_TIMEOUT;

        let exchange = |host: &mut Host, guest: &mut Guest| -> io::Result<()> {
            host.poll()?;
            for _ in 0..4 {
                host.step(DriveInput::default());
            }
            host.poll()?;
            guest.poll(DriveInput::default())?;
            assert!(Instant::now() < deadline, "la sala no avanzó a tiempo");
            std::thread::sleep(Duration::from_millis(2));
            Ok(())
        };

        while guest.round.is_none() {
            exchange(&mut host, &mut guest)?;
        }
        let id = guest.identity.unwrap().0;
        host.local.racer.finished = true;
        host.vote(0, next as u8);
        guest.vote(0, 1)?;
        while guest.round.unwrap().phase != Phase::Grace {
            exchange(&mut host, &mut guest)?;
        }
        let grace = guest.round.unwrap();
        assert_eq!(grace.course, start);
        assert!(grace.seconds > 0);
        assert_eq!(grace.ballots[0], next as u8);
        assert_eq!(grace.ballots[usize::from(id) - 1], NO_VOTE);
        host.step(crate::game::RESET.into());
        assert!(host.local.racer.finished);

        host.peers[0].marble.racer.finished = true;
        while guest.round.unwrap().phase != Phase::Voting {
            exchange(&mut host, &mut guest)?;
        }
        assert_eq!(guest.round.unwrap().seconds, 8);
        guest.vote(42, next as u8)?;
        exchange(&mut host, &mut guest)?;
        assert_eq!(host.round().epoch, 0);
        guest.vote(0, next as u8)?;
        while guest.round.unwrap().epoch == 0 {
            exchange(&mut host, &mut guest)?;
        }
        assert_eq!(host.round().course, next);
        assert_eq!(guest.identity, Some((id, next)));
        assert_eq!(guest.round.unwrap().phase, Phase::Racing);
        assert_eq!(guest.round.unwrap().ballots, [NO_VOTE; MAX_PLAYERS]);
        assert!(
            guest
                .racers
                .iter()
                .all(|racer| !racer.finished && racer.ticks == 0)
        );
        assert!(
            guest
                .racers
                .iter()
                .all(|racer| (racer.position.z - COURSES[next].start().z).abs() < 0.001)
        );
        Ok(())
    }

    #[test]
    fn eliminated_guest_can_vote_and_the_next_circuit_restores_lives() -> io::Result<()> {
        let mut host = Host::listen(
            0,
            RaceMode::ThreeLives,
            SocketAddr::from(([127, 0, 0, 1], 0)),
        )?;
        let mut guest = Guest::connect(&host.listener.local_addr()?.to_string())?;
        let deadline = Instant::now() + CONNECT_TIMEOUT;
        let pump = |host: &mut Host, guest: &mut Guest| -> io::Result<()> {
            host.poll()?;
            for _ in 0..4 {
                host.step(0.into());
            }
            host.poll()?;
            guest.poll(0.into())?;
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
            Ok(())
        };
        while guest.round.is_none() {
            pump(&mut host, &mut guest)?;
        }
        let peer = &mut host.peers[0].marble;
        for _ in 0..3 {
            peer.step(&COURSES[0], crate::game::RESET.into());
            peer.step(&COURSES[0], 0.into());
        }
        while !guest.racers[1].eliminated() {
            pump(&mut host, &mut guest)?;
        }
        assert_eq!(guest.round.unwrap().phase, Phase::Racing);
        assert_eq!(guest.racers[1].ticks, 0);
        guest.vote(0, 2)?;
        while guest.round.unwrap().ballots[1] == NO_VOTE {
            pump(&mut host, &mut guest)?;
        }
        assert!(!host.local.racer.retired());
        host.local.racer.finished = true;
        host.vote(0, 2);
        while guest.round.unwrap().epoch == 0 {
            pump(&mut host, &mut guest)?;
        }
        assert_eq!(guest.round.unwrap().course, 2);
        assert!(
            guest
                .racers
                .iter()
                .all(|racer| racer.lives == Some(3) && !racer.retired())
        );
        Ok(())
    }

    #[test]
    fn tap_between_host_ticks_still_jumps_on_the_selected_course() -> io::Result<()> {
        let course = 4;
        let mut host = Host::listen(
            course,
            RaceMode::Classic,
            SocketAddr::from(([127, 0, 0, 1], 0)),
        )?;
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
        let mut host = Host::listen(
            course,
            RaceMode::Classic,
            SocketAddr::from(([127, 0, 0, 1], 0)),
        )?;
        let host_start = host.local.racer.position;
        let address = host.listener.local_addr()?.to_string();
        let mut first = Guest::connect(&address)?;
        let mut second = Guest::connect(&address)?;
        first.camera = CameraSettings::from_wire(1, 16383, 73, 90).unwrap();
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
                    && moving.position.x < -1.1
                {
                    assert_eq!(second.racers.len(), 3);
                    assert_eq!(moving.camera, first.camera);
                    let room_host = second.racers.iter().find(|racer| racer.id == 1).unwrap();
                    assert_eq!(room_host.position.x, host_start.x);
                    assert_eq!(room_host.position.z, host_start.z);
                    assert_eq!(room_host.ticks, 0);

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
