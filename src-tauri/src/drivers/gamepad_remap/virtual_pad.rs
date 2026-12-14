//! Virtual controller lifecycle over ViGEmBus / LuminalVGBus (`vigem-client`).

use super::mapper::VirtualOutputReport;
use super::profile::OutputTarget;
use vigem_client::{Client, DualShock4Wired, TargetId, Xbox360Wired};

/// Abstract virtual controller backend so the remap engine can be tested without ViGEmBus.
pub trait VirtualPadBackend: Send {
    fn plugin_and_wait(&mut self, target: OutputTarget) -> Result<(), String>;
    fn update(&mut self, report: VirtualOutputReport) -> Result<(), String>;
    fn unplug(&mut self) -> Result<(), String>;
    fn target(&self) -> Option<OutputTarget>;
}

enum ActiveTarget {
    None,
    Xbox360(Xbox360Wired<Client>),
    DualShock4(DualShock4Wired<Client>),
}

/// Real `vigem-client` backend speaking to ViGEmBus or LuminalVGBus.
pub struct VigemVirtualPad {
    active: ActiveTarget,
}

impl VigemVirtualPad {
    pub fn new() -> Self {
        Self {
            active: ActiveTarget::None,
        }
    }
}

impl Default for VigemVirtualPad {
    fn default() -> Self {
        Self::new()
    }
}

impl VirtualPadBackend for VigemVirtualPad {
    fn plugin_and_wait(&mut self, target: OutputTarget) -> Result<(), String> {
        let _ = self.unplug();
        let client = Client::connect().map_err(|e| {
            format!("Could not connect to ViGEmBus / LuminalVGBus ({e}). Ensure the virtual bus driver is installed and running.")
        })?;

        match target {
            OutputTarget::Xbox360Wired => {
                let mut pad = Xbox360Wired::new(client, TargetId::XBOX360_WIRED);
                pad.plugin()
                    .map_err(|e| format!("Failed to plug in virtual Xbox 360 controller: {e}"))?;
                pad.wait_ready()
                    .map_err(|e| format!("Virtual Xbox 360 controller did not become ready: {e}"))?;
                self.active = ActiveTarget::Xbox360(pad);
            }
            OutputTarget::DualShock4Wired => {
                let mut pad = DualShock4Wired::new(client, TargetId::DUALSHOCK4_WIRED);
                pad.plugin()
                    .map_err(|e| format!("Failed to plug in virtual DualShock 4 controller: {e}"))?;
                pad.wait_ready()
                    .map_err(|e| format!("Virtual DualShock 4 controller did not become ready: {e}"))?;
                self.active = ActiveTarget::DualShock4(pad);
            }
        }
        Ok(())
    }

    fn update(&mut self, report: VirtualOutputReport) -> Result<(), String> {
        match (&mut self.active, report) {
            (ActiveTarget::Xbox360(pad), VirtualOutputReport::Xbox360(x)) => pad
                .update(&x)
                .map_err(|e| format!("Virtual Xbox 360 update failed: {e}")),
            (ActiveTarget::DualShock4(pad), VirtualOutputReport::DualShock4(ds4)) => pad
                .update(&ds4)
                .map_err(|e| format!("Virtual DualShock 4 update failed: {e}")),
            (ActiveTarget::None, _) => Err("Virtual controller is not plugged in.".into()),
            _ => Err("Virtual controller target mismatch.".into()),
        }
    }

    fn unplug(&mut self) -> Result<(), String> {
        let prev = std::mem::replace(&mut self.active, ActiveTarget::None);
        match prev {
            ActiveTarget::None => Ok(()),
            ActiveTarget::Xbox360(mut pad) => pad
                .unplug()
                .map_err(|e| format!("Failed to unplug virtual Xbox 360 controller: {e}")),
            ActiveTarget::DualShock4(mut pad) => pad
                .unplug()
                .map_err(|e| format!("Failed to unplug virtual DualShock 4 controller: {e}")),
        }
    }

    fn target(&self) -> Option<OutputTarget> {
        match self.active {
            ActiveTarget::None => None,
            ActiveTarget::Xbox360(_) => Some(OutputTarget::Xbox360Wired),
            ActiveTarget::DualShock4(_) => Some(OutputTarget::DualShock4Wired),
        }
    }
}

impl Drop for VigemVirtualPad {
    fn drop(&mut self) {
        let _ = self.unplug();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    pub(crate) struct MockPadLog {
        pub plugged: Vec<OutputTarget>,
        pub updates: Vec<VirtualOutputReport>,
        pub unplugged_count: usize,
    }

    pub(crate) struct MockVirtualPad {
        current: Option<OutputTarget>,
        pub log: Arc<Mutex<MockPadLog>>,
    }

    impl MockVirtualPad {
        pub(crate) fn new(log: Arc<Mutex<MockPadLog>>) -> Self {
            Self {
                current: None,
                log,
            }
        }
    }

    impl VirtualPadBackend for MockVirtualPad {
        fn plugin_and_wait(&mut self, target: OutputTarget) -> Result<(), String> {
            self.current = Some(target);
            self.log.lock().unwrap().plugged.push(target);
            Ok(())
        }

        fn update(&mut self, report: VirtualOutputReport) -> Result<(), String> {
            if self.current.is_none() {
                return Err("not plugged".into());
            }
            self.log.lock().unwrap().updates.push(report);
            Ok(())
        }

        fn unplug(&mut self) -> Result<(), String> {
            if self.current.take().is_some() {
                self.log.lock().unwrap().unplugged_count += 1;
            }
            Ok(())
        }

        fn target(&self) -> Option<OutputTarget> {
            self.current
        }
    }

    impl Drop for MockVirtualPad {
        fn drop(&mut self) {
            let _ = self.unplug();
        }
    }

    #[test]
    fn mock_virtual_pad_unplugs_on_drop() {
        let log = Arc::new(Mutex::new(MockPadLog::default()));
        {
            let mut pad = MockVirtualPad::new(log.clone());
            pad.plugin_and_wait(OutputTarget::Xbox360Wired).unwrap();
            assert_eq!(pad.target(), Some(OutputTarget::Xbox360Wired));
        }
        assert_eq!(log.lock().unwrap().unplugged_count, 1);
    }
}
