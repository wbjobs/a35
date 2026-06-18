use serde::{Deserialize, Serialize};
use std::time::Duration;
use chrono::{DateTime, Utc};

use crate::game::map::Position;
use crate::game::player::Player;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NpcState {
    Idle,
    Patrol,
    Cautious,
    Chase,
    Alert,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateMachine {
    current_state: NpcState,
    previous_state: NpcState,
    state_start_time: DateTime<Utc>,
    last_seen_player: Option<DateTime<Utc>>,
    last_known_player_position: Option<Position>,
    alert_duration: Duration,
    investigation_timeout: Duration,
    cautious_duration: Duration,
    suspicious_level: f32,
    max_suspicious_level: f32,
    near_suspicious_point: bool,
}

impl StateMachine {
    pub fn new() -> Self {
        Self {
            current_state: NpcState::Patrol,
            previous_state: NpcState::Patrol,
            state_start_time: Utc::now(),
            last_seen_player: None,
            last_known_player_position: None,
            alert_duration: Duration::from_secs(10),
            investigation_timeout: Duration::from_secs(5),
            cautious_duration: Duration::from_secs(8),
            suspicious_level: 0.0,
            max_suspicious_level: 100.0,
            near_suspicious_point: false,
        }
    }

    pub fn current_state(&self) -> NpcState {
        self.current_state
    }

    pub fn state_name(&self) -> &'static str {
        match self.current_state {
            NpcState::Idle => "Idle",
            NpcState::Patrol => "Patrol",
            NpcState::Cautious => "Cautious",
            NpcState::Chase => "Chase",
            NpcState::Alert => "Alert",
        }
    }

    pub fn last_known_player_position(&self) -> Option<Position> {
        self.last_known_player_position
    }

    pub fn update_suspicion(&mut self, amount: f32, player_pos: Position) {
        if amount > 0.0 {
            self.last_seen_player = Some(Utc::now());
            self.last_known_player_position = Some(player_pos);
        }

        self.suspicious_level = (self.suspicious_level + amount)
            .clamp(0.0, self.max_suspicious_level);
    }

    pub fn decay_suspicion(&mut self, delta_time: f32) {
        let decay_rate = match self.current_state {
            NpcState::Cautious => 5.0 * delta_time,
            _ => 10.0 * delta_time,
        };
        self.suspicious_level = (self.suspicious_level - decay_rate).max(0.0);
    }

    pub fn has_line_of_sight_to_player(&self) -> bool {
        self.last_seen_player.is_some()
            && Utc::now().signed_duration_since(self.last_seen_player.unwrap())
                .to_std()
                .unwrap_or_default()
                < Duration::from_millis(500)
    }

    pub fn should_alert(&self) -> bool {
        self.suspicious_level >= self.max_suspicious_level
    }

    pub fn state_elapsed(&self) -> Duration {
        Utc::now()
            .signed_duration_since(self.state_start_time)
            .to_std()
            .unwrap_or_default()
    }

    pub fn transition_to(&mut self, new_state: NpcState) {
        if self.current_state != new_state {
            self.previous_state = self.current_state;
            self.current_state = new_state;
            self.state_start_time = Utc::now();
        }
    }

    pub fn set_near_suspicious_point(&mut self, near: bool) {
        self.near_suspicious_point = near;
    }

    pub fn is_near_suspicious_point(&self) -> bool {
        self.near_suspicious_point
    }

    pub fn evaluate_state(&mut self, _npc_pos: &Position, players: &[Player]) {
        let visible_players: Vec<&Player> = players
            .iter()
            .filter(|p| p.is_alive && self.last_known_player_position.map_or(false, |pos| pos == p.position))
            .collect();

        let has_visible_target = !visible_players.is_empty();
        let time_since_last_seen = self
            .last_seen_player
            .map(|t| {
                Utc::now()
                    .signed_duration_since(t)
                    .to_std()
                    .unwrap_or_default()
            })
            .unwrap_or(Duration::from_secs(u64::MAX));

        match self.current_state {
            NpcState::Idle => {
                if self.should_alert() {
                    self.transition_to(NpcState::Alert);
                } else if has_visible_target {
                    self.transition_to(NpcState::Chase);
                } else if self.near_suspicious_point {
                    self.transition_to(NpcState::Cautious);
                } else if self.state_elapsed() > Duration::from_secs(3) {
                    self.transition_to(NpcState::Patrol);
                }
            }

            NpcState::Patrol => {
                if self.should_alert() {
                    self.transition_to(NpcState::Alert);
                } else if has_visible_target {
                    self.transition_to(NpcState::Chase);
                } else if self.suspicious_level > 50.0
                    && time_since_last_seen < self.investigation_timeout
                {
                    self.transition_to(NpcState::Alert);
                } else if self.near_suspicious_point {
                    self.transition_to(NpcState::Cautious);
                }
            }

            NpcState::Cautious => {
                if self.should_alert() {
                    self.transition_to(NpcState::Alert);
                } else if has_visible_target {
                    self.transition_to(NpcState::Chase);
                } else if self.suspicious_level > 50.0 {
                    self.transition_to(NpcState::Alert);
                } else if !self.near_suspicious_point
                    && self.state_elapsed() > self.cautious_duration
                {
                    self.transition_to(NpcState::Patrol);
                }
            }

            NpcState::Chase => {
                if !has_visible_target
                    && time_since_last_seen > self.investigation_timeout
                {
                    if self.suspicious_level > 30.0 {
                        self.transition_to(NpcState::Alert);
                    } else if self.near_suspicious_point {
                        self.transition_to(NpcState::Cautious);
                    } else {
                        self.transition_to(NpcState::Patrol);
                    }
                }
            }

            NpcState::Alert => {
                if has_visible_target {
                    self.transition_to(NpcState::Chase);
                } else if self.state_elapsed() > self.alert_duration
                    || self.suspicious_level < 20.0
                {
                    if self.near_suspicious_point {
                        self.transition_to(NpcState::Cautious);
                    } else {
                        self.transition_to(NpcState::Patrol);
                    }
                    self.suspicious_level = 0.0;
                    self.last_known_player_position = None;
                }
            }
        }
    }

    pub fn is_in_combat(&self) -> bool {
        matches!(self.current_state, NpcState::Chase | NpcState::Alert)
    }

    pub fn suspicious_level(&self) -> f32 {
        self.suspicious_level
    }
}

impl Default for StateMachine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_state_machine_initialization() {
        let sm = StateMachine::new();
        assert_eq!(sm.current_state(), NpcState::Patrol);
        assert_eq!(sm.suspicious_level(), 0.0);
    }

    #[test]
    fn test_state_transition() {
        let mut sm = StateMachine::new();
        sm.transition_to(NpcState::Chase);
        assert_eq!(sm.current_state(), NpcState::Chase);
    }

    #[test]
    fn test_suspicion_update() {
        let mut sm = StateMachine::new();
        let pos = Position::new(10, 10);
        sm.update_suspicion(50.0, pos);
        assert_eq!(sm.suspicious_level(), 50.0);
        assert!(sm.last_known_player_position().is_some());
    }

    #[test]
    fn test_suspicion_decay() {
        let mut sm = StateMachine::new();
        let pos = Position::new(10, 10);
        sm.update_suspicion(50.0, pos);
        sm.decay_suspicion(2.0);
        assert!(sm.suspicious_level() < 50.0);
    }

    #[test]
    fn test_cautious_slower_decay() {
        let mut sm_normal = StateMachine::new();
        let mut sm_cautious = StateMachine::new();
        let pos = Position::new(10, 10);

        sm_normal.update_suspicion(50.0, pos);
        sm_cautious.update_suspicion(50.0, pos);

        sm_cautious.transition_to(NpcState::Cautious);

        sm_normal.decay_suspicion(2.0);
        sm_cautious.decay_suspicion(2.0);

        assert!(sm_cautious.suspicious_level() > sm_normal.suspicious_level());
    }

    #[test]
    fn test_patrol_to_cautious() {
        let mut sm = StateMachine::new();
        sm.set_near_suspicious_point(true);
        sm.evaluate_state(&Position::new(10, 10), &[]);
        assert_eq!(sm.current_state(), NpcState::Cautious);
    }

    #[test]
    fn test_cautious_to_patrol() {
        let mut sm = StateMachine::new();
        sm.transition_to(NpcState::Cautious);
        sm.set_near_suspicious_point(false);
        sm.evaluate_state(&Position::new(10, 10), &[]);
    }
}
