//! Proximity trigger volumes and scene transition portals.

use crate::schema::{PortalSpec, TriggerSpec};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriggerEvent {
    Entered(String),
    Exited(String),
}

#[derive(Clone, Debug, Default)]
pub struct TriggerSystem {
    triggers: Vec<TriggerSpec>,
    portals: Vec<PortalSpec>,
    active_triggers: HashSet<String>,
}

impl TriggerSystem {
    pub fn new(triggers: Vec<TriggerSpec>, portals: Vec<PortalSpec>) -> Self {
        Self {
            triggers,
            portals,
            active_triggers: HashSet::new(),
        }
    }

    pub fn update(&mut self, px: f32, pz: f32) -> Vec<TriggerEvent> {
        let mut events = Vec::new();
        for tr in &self.triggers {
            let dx = px - tr.x;
            let dz = pz - tr.z;
            let inside = dx * dx + dz * dz <= tr.radius * tr.radius;
            let was_inside = self.active_triggers.contains(&tr.id);
            if inside && !was_inside {
                self.active_triggers.insert(tr.id.clone());
                events.push(TriggerEvent::Entered(tr.id.clone()));
            } else if !inside && was_inside {
                self.active_triggers.remove(&tr.id);
                events.push(TriggerEvent::Exited(tr.id.clone()));
            }
        }
        events
    }

    pub fn is_inside(&self, id: &str) -> bool {
        self.active_triggers.contains(id)
    }

    pub fn nearest_portal(&self, px: f32, pz: f32) -> Option<&PortalSpec> {
        self.portals.iter().find(|p| {
            let dx = px - p.x;
            let dz = pz - p.z;
            dx * dx + dz * dz <= p.radius * p.radius
        })
    }

    pub fn portals(&self) -> &[PortalSpec] {
        &self.portals
    }

    pub fn triggers(&self) -> &[TriggerSpec] {
        &self.triggers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_enter_and_exit_events_once_per_crossing() {
        let mut sys = TriggerSystem::new(
            vec![TriggerSpec {
                id: "camp".into(),
                x: 5.0,
                z: 5.0,
                radius: 2.0,
                label: None,
            }],
            vec![],
        );
        assert!(sys.update(0.0, 0.0).is_empty());
        assert_eq!(sys.update(5.0, 5.0), vec![TriggerEvent::Entered("camp".into())]);
        assert!(sys.update(5.5, 5.0).is_empty());
        assert_eq!(sys.update(10.0, 10.0), vec![TriggerEvent::Exited("camp".into())]);
    }
}
