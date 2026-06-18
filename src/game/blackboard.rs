use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::game::map::Position;

const DEFAULT_TTL_SECS: u64 = 60;
const NEARBY_RADIUS: i32 = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuspiciousPoint {
    pub id: Uuid,
    pub position: Position,
    pub discovered_by: Uuid,
    pub discovered_at: u64,
    pub ttl_secs: u64,
    pub intensity: f32,
}

impl SuspiciousPoint {
    pub fn new(position: Position, discovered_by: Uuid, discovered_at: u64) -> Self {
        Self {
            id: Uuid::new_v4(),
            position,
            discovered_by,
            discovered_at,
            ttl_secs: DEFAULT_TTL_SECS,
            intensity: 100.0,
        }
    }

    pub fn with_ttl(mut self, ttl_secs: u64) -> Self {
        self.ttl_secs = ttl_secs;
        self
    }

    pub fn with_intensity(mut self, intensity: f32) -> Self {
        self.intensity = intensity.clamp(0.0, 100.0);
        self
    }

    pub fn is_expired(&self, current_tick: u64, tick_rate_hz: f32) -> bool {
        let elapsed_ticks = current_tick.saturating_sub(self.discovered_at);
        let elapsed_secs = elapsed_ticks as f32 / tick_rate_hz;
        elapsed_secs >= self.ttl_secs as f32
    }

    pub fn remaining_secs(&self, current_tick: u64, tick_rate_hz: f32) -> f32 {
        let elapsed_ticks = current_tick.saturating_sub(self.discovered_at);
        let elapsed_secs = elapsed_ticks as f32 / tick_rate_hz;
        (self.ttl_secs as f32 - elapsed_secs).max(0.0)
    }

    pub fn decayed_intensity(&self, current_tick: u64, tick_rate_hz: f32) -> f32 {
        let remaining = self.remaining_secs(current_tick, tick_rate_hz);
        let ratio = remaining / self.ttl_secs as f32;
        self.intensity * ratio
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedBlackboard {
    points: Vec<SuspiciousPoint>,
    tick_rate_hz: f32,
}

impl SharedBlackboard {
    pub fn new(tick_rate_hz: f32) -> Self {
        Self {
            points: Vec::new(),
            tick_rate_hz,
        }
    }

    pub fn report_suspicious(
        &mut self,
        position: Position,
        discovered_by: Uuid,
        current_tick: u64,
        intensity: f32,
    ) -> Uuid {
        let dedup_radius = 3;
        self.points.retain(|p| {
            p.position.distance_to(&position) > dedup_radius as f32
                || p.discovered_by != discovered_by
        });

        let point =
            SuspiciousPoint::new(position, discovered_by, current_tick).with_intensity(intensity);
        let id = point.id;
        self.points.push(point);
        id
    }

    pub fn expire_old_entries(&mut self, current_tick: u64) {
        self.points
            .retain(|p| !p.is_expired(current_tick, self.tick_rate_hz));
    }

    pub fn get_nearby_suspicious(&self, position: &Position, current_tick: u64) -> Vec<&SuspiciousPoint> {
        self.points
            .iter()
            .filter(|p| {
                !p.is_expired(current_tick, self.tick_rate_hz)
                    && p.position.distance_to(position) <= NEARBY_RADIUS as f32
            })
            .collect()
    }

    pub fn has_nearby_suspicious(&self, position: &Position, current_tick: u64) -> bool {
        !self.get_nearby_suspicious(position, current_tick).is_empty()
    }

    pub fn get_nearest_suspicious(&self, position: &Position, current_tick: u64) -> Option<&SuspiciousPoint> {
        self.get_nearby_suspicious(position, current_tick)
            .into_iter()
            .min_by(|a, b| {
                a.position
                    .distance_to(position)
                    .partial_cmp(&b.position.distance_to(position))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    }

    pub fn get_all_points(&self) -> &[SuspiciousPoint] {
        &self.points
    }

    pub fn clear(&mut self) {
        self.points.clear();
    }

    pub fn point_count(&self) -> usize {
        self.points.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_suspicious_point_creation() {
        let point = SuspiciousPoint::new(Position::new(10, 10), Uuid::new_v4(), 0);
        assert_eq!(point.position, Position::new(10, 10));
        assert_eq!(point.ttl_secs, 60);
        assert_eq!(point.intensity, 100.0);
    }

    #[test]
    fn test_suspicious_point_expiry() {
        let point = SuspiciousPoint::new(Position::new(10, 10), Uuid::new_v4(), 0);
        assert!(!point.is_expired(0, 10.0));
        assert!(point.is_expired(600, 10.0));
        assert!(!point.is_expired(500, 10.0));
    }

    #[test]
    fn test_suspicious_point_decay() {
        let point = SuspiciousPoint::new(Position::new(10, 10), Uuid::new_v4(), 0);
        let decayed = point.decayed_intensity(300, 10.0);
        assert!(decayed < 100.0);
        assert!(decayed > 0.0);
    }

    #[test]
    fn test_blackboard_report_and_query() {
        let mut bb = SharedBlackboard::new(10.0);
        let npc_id = Uuid::new_v4();

        bb.report_suspicious(Position::new(10, 10), npc_id, 0, 80.0);
        bb.report_suspicious(Position::new(20, 20), npc_id, 0, 60.0);
        bb.report_suspicious(Position::new(50, 50), npc_id, 0, 40.0);

        let nearby = bb.get_nearby_suspicious(&Position::new(11, 11), 0);
        assert_eq!(nearby.len(), 1);
        assert_eq!(nearby[0].position, Position::new(10, 10));
    }

    #[test]
    fn test_blackboard_expiry() {
        let mut bb = SharedBlackboard::new(10.0);
        let npc_id = Uuid::new_v4();

        bb.report_suspicious(Position::new(10, 10), npc_id, 0, 80.0);
        assert_eq!(bb.point_count(), 1);

        bb.expire_old_entries(600);
        assert_eq!(bb.point_count(), 0);
    }

    #[test]
    fn test_blackboard_dedup() {
        let mut bb = SharedBlackboard::new(10.0);
        let npc_id = Uuid::new_v4();

        bb.report_suspicious(Position::new(10, 10), npc_id, 0, 80.0);
        bb.report_suspicious(Position::new(10, 11), npc_id, 100, 90.0);

        assert_eq!(bb.point_count(), 1);
        assert_eq!(bb.points[0].intensity, 90.0);
    }

    #[test]
    fn test_has_nearby_suspicious() {
        let mut bb = SharedBlackboard::new(10.0);
        let npc_id = Uuid::new_v4();

        assert!(!bb.has_nearby_suspicious(&Position::new(10, 10), 0));

        bb.report_suspicious(Position::new(12, 12), npc_id, 0, 80.0);
        assert!(bb.has_nearby_suspicious(&Position::new(10, 10), 0));
    }
}
