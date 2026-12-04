use crate::{
    course::COURSES,
    game::{MAX_PLAYERS, Racer},
};
use std::time::{Duration, Instant};

const RACE_GRACE: Duration = Duration::from_secs(25);
const VOTE_TIME: Duration = Duration::from_secs(8);
pub const NO_VOTE: u8 = u8::MAX;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    #[default]
    Racing,
    Grace,
    Voting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundView {
    pub epoch: u32,
    pub course: usize,
    pub phase: Phase,
    pub seconds: u8,
    pub ballots: [u8; MAX_PLAYERS],
}

impl RoundView {
    pub fn can_vote(self, racer: Racer) -> bool {
        racer.retired() || self.phase == Phase::Voting
    }

    pub fn votes(self, course: usize) -> usize {
        self.ballots
            .iter()
            .filter(|&&choice| usize::from(choice) == course)
            .count()
    }
}

pub struct Round {
    pub view: RoundView,
    deadline: Option<Instant>,
}

impl Round {
    pub fn new(course: usize, epoch: u32) -> Self {
        Self {
            view: RoundView {
                epoch,
                course,
                phase: Phase::Racing,
                seconds: 0,
                ballots: [NO_VOTE; MAX_PLAYERS],
            },
            deadline: None,
        }
    }

    pub fn clear_vote(&mut self, id: u8) {
        self.view.ballots[usize::from(id) - 1] = NO_VOTE;
    }

    pub fn vote(&mut self, racer: Racer, epoch: u32, course: u8) {
        if epoch == self.view.epoch
            && self.view.can_vote(racer)
            && usize::from(course) < COURSES.len()
        {
            self.view.ballots[usize::from(racer.id) - 1] = course;
        }
    }

    pub fn update(&mut self, racers: u8, retired: u8, finished: u8, now: Instant) -> Option<usize> {
        for (index, ballot) in self.view.ballots.iter_mut().enumerate() {
            if racers & (1 << index) == 0 {
                *ballot = NO_VOTE;
            }
        }
        let total = racers.count_ones();
        let done = (retired & racers).count_ones();
        let arrived = (finished & racers).count_ones();
        let expired = self.deadline.is_some_and(|deadline| now >= deadline);
        if self.view.phase != Phase::Voting {
            if done == total || (self.view.phase == Phase::Grace && expired) {
                self.view.phase = Phase::Voting;
                self.deadline = Some(now + VOTE_TIME);
            } else if arrived >= total.div_ceil(2) {
                if self.view.phase == Phase::Racing {
                    self.view.phase = Phase::Grace;
                    self.deadline = Some(now + RACE_GRACE);
                }
            } else {
                self.view.phase = Phase::Racing;
                self.deadline = None;
            }
        }
        self.view.seconds = self.deadline.map_or(0, |deadline| {
            let time = deadline.saturating_duration_since(now);
            (time.as_secs() + u64::from(time.subsec_nanos() != 0)) as u8
        });
        if self.view.phase == Phase::Voting
            && (self.view.seconds == 0
                || self
                    .view
                    .ballots
                    .iter()
                    .filter(|&&vote| vote != NO_VOTE)
                    .count()
                    == total as usize)
        {
            // In a tie, or without ballots, rotate to the next equally preferred course.
            let mut winner = (self.view.course + 1) % COURSES.len();
            for offset in 2..=COURSES.len() {
                let candidate = (self.view.course + offset) % COURSES.len();
                if self.view.votes(candidate) > self.view.votes(winner) {
                    winner = candidate;
                }
            }
            return Some(winner);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn racer(id: u8, finished: bool) -> Racer {
        Racer {
            id,
            finished,
            ..Racer::default()
        }
    }

    #[test]
    fn early_votes_wait_for_the_race_and_unanimous_participation_closes_immediately() {
        let now = Instant::now();
        let mut round = Round::new(0, 7);
        round.vote(racer(1, true), 7, 3);
        round.vote(racer(2, false), 7, 3);
        assert_eq!(round.view.ballots[1], NO_VOTE);
        assert_eq!(round.update(0b111, 1, 1, now), None);
        assert_eq!(round.view.phase, Phase::Racing);
        assert_eq!(round.update(0b111, 0b011, 0b011, now), None);
        assert_eq!(round.view.seconds, 25);
        round.vote(racer(2, true), 7, 3);
        assert_eq!(round.update(0b111, 0b111, 0b111, now), None);
        assert_eq!(round.view.seconds, 8);
        round.vote(racer(3, true), 6, 3);
        assert_eq!(round.update(0b111, 0b111, 0b111, now), None);
        round.vote(racer(3, true), 7, 4);
        assert_eq!(round.update(0b111, 0b111, 0b111, now), Some(3));
    }

    #[test]
    fn grace_then_vote_timer_and_disconnected_ballots() {
        let now = Instant::now();
        let mut round = Round::new(1, 0);
        round.vote(racer(1, true), 0, 0);
        round.vote(racer(2, true), 0, 4);
        assert_eq!(round.update(0b1111, 0b11, 0b11, now), None);
        assert_eq!(round.update(0b1101, 0b1, 0b1, now + RACE_GRACE), None);
        assert_eq!(round.view.seconds, 8);
        assert_eq!(round.view.ballots[1], NO_VOTE);
        round.vote(racer(3, false), 0, 2);
        assert_eq!(
            round.update(0b1101, 0b1, 0b1, now + RACE_GRACE + VOTE_TIME),
            Some(2)
        );
    }

    #[test]
    fn no_votes_rotates_and_a_join_can_restore_racing_before_the_deadline() {
        let now = Instant::now();
        let mut round = Round::new(COURSES.len() - 1, 0);
        round.update(0b11, 1, 1, now);
        round.update(0b111, 1, 1, now + Duration::from_secs(1));
        assert_eq!(round.view.phase, Phase::Racing);
        assert_eq!(round.update(1, 1, 1, now), None);
        assert_eq!(round.update(1, 1, 1, now + VOTE_TIME), Some(0));
    }
}
