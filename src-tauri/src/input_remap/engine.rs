//! Pure Rust software-remap state machine.
//!
//! Designed to be fast (in-memory, deterministic, zero OS calls) so the Windows
//! `WH_KEYBOARD_LL` hook callback never blocks, and completely unit-testable
//! across platforms.

use std::collections::HashMap;

use super::config::{
    is_unsafe_left_click_trigger, InputRemapConfig, MacroPlayMode, MacroStep, RemapAction,
    RemapProfile, RemapRule, TriggerMode,
};
use super::keycodes::{
    default_scan_code, is_alt_vk, is_ctrl_vk, is_shift_vk, is_win_vk, KeySpec,
};
use super::mouse::{is_mouse_vk, is_wheel_vk};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PhysicalKey {
    pub vk: u16,
    pub extended: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyInputEvent {
    pub vk: u16,
    pub scan_code: u16,
    pub extended: bool,
    pub is_down: bool,
    pub device_vid_pid: Option<String>,
    pub app_exe: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InjectKeyOp {
    KeyDown(KeySpec),
    KeyUp(KeySpec),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineEffect {
    PassThrough,
    SuppressAndEmit(Vec<InjectKeyOp>),
    SuppressAndStartMacro {
        run_id: u64,
        steps: Vec<MacroStep>,
        play: MacroPlayMode,
        repeat_count: u32,
    },
    SuppressAndStopMacro(u64),
    SuppressAndRunScript {
        script_id: String,
        device_vid_pid: Option<String>,
        app_exe: Option<String>,
    },
    KillAll {
        release_ops: Vec<InjectKeyOp>,
        stop_macros: Vec<u64>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReleaseState {
    pub ops: Vec<InjectKeyOp>,
    pub stop_macros: Vec<u64>,
}

#[derive(Clone, Debug)]
struct MatchedSet {
    press: Option<RemapRule>,
    double_tap: Option<RemapRule>,
    hold: Option<RemapRule>,
}

#[derive(Clone, Debug)]
struct PendingDoubleTap {
    phys: PhysicalKey,
    event: KeyInputEvent,
    first_down_ms: u64,
    window_ms: u64,
    press_rule: Option<RemapRule>,
    double_tap_rule: RemapRule,
}

#[derive(Clone, Debug)]
enum ActivePress {
    Passthrough,
    Key(KeySpec),
    Combo {
        mods: Vec<KeySpec>,
        target: KeySpec,
    },
    LayerHold {
        layer: String,
        tap_spec: Option<KeySpec>,
        used_other_key: bool,
    },
    PendingTrigger {
        event: KeyInputEvent,
        down_ms: u64,
        press_rule: Option<RemapRule>,
        double_tap_rule: Option<RemapRule>,
        hold_rule: Option<RemapRule>,
    },
    MacroHeld(u64),
    MacroOrScript,
}

#[derive(Clone, Debug, Default)]
struct ModifierState {
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
}

impl ModifierState {
    fn update(&mut self, vk: u16, is_down: bool) {
        if is_ctrl_vk(vk) {
            self.ctrl = is_down;
        } else if is_alt_vk(vk) {
            self.alt = is_down;
        } else if is_shift_vk(vk) {
            self.shift = is_down;
        } else if is_win_vk(vk) {
            self.win = is_down;
        }
    }
}

pub struct RemapEngine {
    config: InputRemapConfig,
    modifiers: ModifierState,
    layer_stack: Vec<String>,
    active_presses: HashMap<PhysicalKey, ActivePress>,
    awaiting_double_tap: Option<PendingDoubleTap>,
    toggled_macros: HashMap<String, u64>,
    queued_effects: Vec<EngineEffect>,
    next_run_id: u64,
    fallback_clock_ms: u64,
}

impl RemapEngine {
    pub fn new(config: InputRemapConfig) -> Self {
        Self {
            config,
            modifiers: ModifierState::default(),
            layer_stack: Vec::new(),
            active_presses: HashMap::new(),
            awaiting_double_tap: None,
            toggled_macros: HashMap::new(),
            queued_effects: Vec::new(),
            next_run_id: 1,
            fallback_clock_ms: 0,
        }
    }

    pub fn config(&self) -> &InputRemapConfig {
        &self.config
    }

    pub fn update_config(&mut self, config: InputRemapConfig) -> ReleaseState {
        let release = self.release_all();
        self.config = config;
        release
    }

    pub fn active_layers(&self) -> &[String] {
        &self.layer_stack
    }

    pub fn has_pending_timers(&self) -> bool {
        self.awaiting_double_tap.is_some()
            || self
                .active_presses
                .values()
                .any(|p| matches!(p, ActivePress::PendingTrigger { .. }))
    }

    /// Drains any secondary effects produced by flushing deferred taps before a new event.
    pub fn drain_pending_effects(&mut self) -> Vec<EngineEffect> {
        std::mem::take(&mut self.queued_effects)
    }

    fn alloc_run_id(&mut self) -> u64 {
        let id = self.next_run_id;
        self.next_run_id = self.next_run_id.wrapping_add(1).max(1);
        id
    }

    /// Processes one physical input event using a monotonic fallback timestamp (for legacy callers/tests).
    pub fn handle_event(&mut self, event: &KeyInputEvent) -> EngineEffect {
        let now_ms = self.fallback_clock_ms;
        self.fallback_clock_ms = self.fallback_clock_ms.saturating_add(10);
        self.handle_event_at(event, now_ms)
    }

    /// Processes one physical keyboard or mouse event at `now_ms` and returns the immediate hook decision.
    pub fn handle_event_at(&mut self, event: &KeyInputEvent, now_ms: u64) -> EngineEffect {
        self.modifiers.update(event.vk, event.is_down);

        if event.is_down && self.matches_kill_shortcut(event.vk) {
            let release = self.release_all();
            self.config.enabled = false;
            return EngineEffect::KillAll {
                release_ops: release.ops,
                stop_macros: release.stop_macros,
            };
        }

        if !self.config.enabled {
            return EngineEffect::PassThrough;
        }

        let phys = PhysicalKey {
            vk: event.vk,
            extended: event.extended,
        };

        if !event.is_down {
            return self.handle_key_up(phys, now_ms);
        }

        // Check if we were awaiting a second tap for double-tap detection.
        if let Some(pending) = self.awaiting_double_tap.take() {
            if pending.phys == phys && now_ms.saturating_sub(pending.first_down_ms) <= pending.window_ms
            {
                return self.activate_rule(phys, &pending.double_tap_rule, &pending.event);
            }
            let flushed = self.flush_deferred_tap(pending.press_rule.as_ref(), &pending.event);
            self.queued_effects.push(flushed);
        }

        // Repeat while physical key is already held: keep the original output consistent.
        if let Some(existing) = self.active_presses.get(&phys).cloned() {
            return match existing {
                ActivePress::Passthrough => EngineEffect::PassThrough,
                ActivePress::Key(spec) => {
                    EngineEffect::SuppressAndEmit(vec![InjectKeyOp::KeyDown(spec)])
                }
                ActivePress::Combo { target, .. } => {
                    EngineEffect::SuppressAndEmit(vec![InjectKeyOp::KeyDown(target)])
                }
                ActivePress::PendingTrigger {
                    event: ref orig,
                    down_ms,
                    ref press_rule,
                    ref hold_rule,
                    ..
                } => {
                    if let Some(hr) = hold_rule {
                        if now_ms.saturating_sub(down_ms) >= u64::from(hr.trigger.timing()) {
                            let hr_clone = hr.clone();
                            let orig_clone = orig.clone();
                            return self.activate_rule(phys, &hr_clone, &orig_clone);
                        }
                    } else if let Some(pr) = press_rule {
                        if now_ms.saturating_sub(down_ms) >= 350 {
                            let pr_clone = pr.clone();
                            let orig_clone = orig.clone();
                            return self.activate_rule(phys, &pr_clone, &orig_clone);
                        }
                    }
                    EngineEffect::SuppressAndEmit(Vec::new())
                }
                ActivePress::LayerHold { .. }
                | ActivePress::MacroHeld(_)
                | ActivePress::MacroOrScript => EngineEffect::SuppressAndEmit(Vec::new()),
            };
        }

        // Another physical key was pressed: any held layer-tap key becomes a pure layer hold.
        for active in self.active_presses.values_mut() {
            if let ActivePress::LayerHold { used_other_key, .. } = active {
                *used_other_key = true;
            }
        }

        let matched = self.match_rules(event);
        if matched.double_tap.is_some() || matched.hold.is_some() {
            self.active_presses.insert(
                phys,
                ActivePress::PendingTrigger {
                    event: event.clone(),
                    down_ms: now_ms,
                    press_rule: matched.press,
                    double_tap_rule: matched.double_tap,
                    hold_rule: matched.hold,
                },
            );
            return EngineEffect::SuppressAndEmit(Vec::new());
        }

        let Some(rule) = matched.press else {
            self.active_presses.insert(phys, ActivePress::Passthrough);
            return EngineEffect::PassThrough;
        };

        self.activate_rule(phys, &rule, event)
    }

    /// Advances hold and double-tap timers at `now_ms`, returning any triggered/flushed effects.
    pub fn tick(&mut self, now_ms: u64) -> Vec<EngineEffect> {
        let mut effects = self.drain_pending_effects();
        if !self.config.enabled {
            return effects;
        }

        if let Some(pending) = self.awaiting_double_tap.take() {
            if now_ms.saturating_sub(pending.first_down_ms) > pending.window_ms {
                let eff = self.flush_deferred_tap(pending.press_rule.as_ref(), &pending.event);
                effects.push(eff);
            } else {
                self.awaiting_double_tap = Some(pending);
            }
        }

        let due_holds: Vec<(PhysicalKey, RemapRule, KeyInputEvent, bool)> = self
            .active_presses
            .iter()
            .filter_map(|(&phys, active)| {
                let ActivePress::PendingTrigger {
                    event,
                    down_ms,
                    press_rule,
                    double_tap_rule,
                    hold_rule,
                } = active
                else {
                    return None;
                };
                if let Some(hr) = hold_rule {
                    if now_ms.saturating_sub(*down_ms) >= u64::from(hr.trigger.timing()) {
                        return Some((phys, hr.clone(), event.clone(), false));
                    }
                } else if let Some(dtr) = double_tap_rule {
                    // Held past the double-tap window without releasing -> fall back to press/passthrough down.
                    if now_ms.saturating_sub(*down_ms) > u64::from(dtr.trigger.timing()) {
                        if let Some(pr) = press_rule {
                            return Some((phys, pr.clone(), event.clone(), false));
                        }
                        return Some((phys, dtr.clone(), event.clone(), true));
                    }
                }
                None
            })
            .collect();

        for (phys, rule, orig, passthrough_down) in due_holds {
            if passthrough_down {
                let spec = resolve_spec(orig.vk, Some(orig.scan_code), orig.extended);
                self.active_presses.insert(phys, ActivePress::Key(spec));
                effects.push(EngineEffect::SuppressAndEmit(vec![InjectKeyOp::KeyDown(spec)]));
            } else {
                effects.push(self.activate_rule(phys, &rule, &orig));
            }
        }

        effects
    }

    fn activate_rule(
        &mut self,
        phys: PhysicalKey,
        rule: &RemapRule,
        event: &KeyInputEvent,
    ) -> EngineEffect {
        match &rule.action {
            RemapAction::Key {
                vk,
                scan_code,
                extended,
                ..
            } => {
                let spec = resolve_spec(*vk, *scan_code, *extended);
                self.active_presses.insert(phys, ActivePress::Key(spec));
                EngineEffect::SuppressAndEmit(vec![InjectKeyOp::KeyDown(spec)])
            }
            RemapAction::Combo {
                modifiers,
                vk,
                scan_code,
                extended,
                ..
            } => {
                let mod_specs: Vec<KeySpec> = modifiers
                    .iter()
                    .map(|&mod_vk| {
                        let (sc, ext) = default_scan_code(mod_vk);
                        KeySpec::new(mod_vk, sc, ext)
                    })
                    .collect();
                let target = resolve_spec(*vk, *scan_code, *extended);
                let mut ops = Vec::with_capacity(mod_specs.len() + 1);
                for &m in &mod_specs {
                    ops.push(InjectKeyOp::KeyDown(m));
                }
                ops.push(InjectKeyOp::KeyDown(target));
                self.active_presses.insert(
                    phys,
                    ActivePress::Combo {
                        mods: mod_specs,
                        target,
                    },
                );
                EngineEffect::SuppressAndEmit(ops)
            }
            RemapAction::Macro {
                steps,
                play,
                repeat_count,
            } => {
                let effective_play = if is_wheel_vk(event.vk) && *play == MacroPlayMode::WhileHeld {
                    MacroPlayMode::Once
                } else {
                    *play
                };
                match effective_play {
                    MacroPlayMode::Toggle => {
                        if let Some(existing_id) = self.toggled_macros.remove(&rule.id) {
                            self.active_presses.insert(phys, ActivePress::MacroOrScript);
                            return EngineEffect::SuppressAndStopMacro(existing_id);
                        }
                        let run_id = self.alloc_run_id();
                        self.toggled_macros.insert(rule.id.clone(), run_id);
                        self.active_presses.insert(phys, ActivePress::MacroOrScript);
                        EngineEffect::SuppressAndStartMacro {
                            run_id,
                            steps: steps.clone(),
                            play: MacroPlayMode::Toggle,
                            repeat_count: 1,
                        }
                    }
                    MacroPlayMode::WhileHeld => {
                        let run_id = self.alloc_run_id();
                        self.active_presses
                            .insert(phys, ActivePress::MacroHeld(run_id));
                        EngineEffect::SuppressAndStartMacro {
                            run_id,
                            steps: steps.clone(),
                            play: MacroPlayMode::WhileHeld,
                            repeat_count: 1,
                        }
                    }
                    MacroPlayMode::Once | MacroPlayMode::Repeat => {
                        let run_id = self.alloc_run_id();
                        self.active_presses.insert(phys, ActivePress::MacroOrScript);
                        EngineEffect::SuppressAndStartMacro {
                            run_id,
                            steps: steps.clone(),
                            play: effective_play,
                            repeat_count: *repeat_count,
                        }
                    }
                }
            }
            RemapAction::LayerHold {
                layer,
                tap_vk,
                tap_scan_code,
                tap_extended,
                ..
            } => {
                let tap_spec = tap_vk
                    .filter(|&vk| vk != 0)
                    .map(|vk| resolve_spec(vk, *tap_scan_code, *tap_extended));
                self.layer_stack.push(layer.clone());
                self.active_presses.insert(
                    phys,
                    ActivePress::LayerHold {
                        layer: layer.clone(),
                        tap_spec,
                        used_other_key: false,
                    },
                );
                EngineEffect::SuppressAndEmit(Vec::new())
            }
            RemapAction::Script { script_id } => {
                self.active_presses
                    .insert(phys, ActivePress::MacroOrScript);
                EngineEffect::SuppressAndRunScript {
                    script_id: script_id.clone(),
                    device_vid_pid: event.device_vid_pid.clone(),
                    app_exe: event.app_exe.clone(),
                }
            }
        }
    }

    fn flush_deferred_tap(
        &mut self,
        press_rule: Option<&RemapRule>,
        orig_event: &KeyInputEvent,
    ) -> EngineEffect {
        let Some(rule) = press_rule else {
            let spec = resolve_spec(orig_event.vk, Some(orig_event.scan_code), orig_event.extended);
            return EngineEffect::SuppressAndEmit(vec![
                InjectKeyOp::KeyDown(spec),
                InjectKeyOp::KeyUp(spec),
            ]);
        };
        self.tap_rule(rule, orig_event)
    }

    fn tap_rule(&mut self, rule: &RemapRule, orig_event: &KeyInputEvent) -> EngineEffect {
        match &rule.action {
            RemapAction::Key {
                vk,
                scan_code,
                extended,
                ..
            } => {
                let spec = resolve_spec(*vk, *scan_code, *extended);
                EngineEffect::SuppressAndEmit(vec![
                    InjectKeyOp::KeyDown(spec),
                    InjectKeyOp::KeyUp(spec),
                ])
            }
            RemapAction::Combo {
                modifiers,
                vk,
                scan_code,
                extended,
                ..
            } => {
                let mod_specs: Vec<KeySpec> = modifiers
                    .iter()
                    .map(|&mod_vk| {
                        let (sc, ext) = default_scan_code(mod_vk);
                        KeySpec::new(mod_vk, sc, ext)
                    })
                    .collect();
                let target = resolve_spec(*vk, *scan_code, *extended);
                let mut ops = Vec::with_capacity(mod_specs.len() * 2 + 2);
                for &m in &mod_specs {
                    ops.push(InjectKeyOp::KeyDown(m));
                }
                ops.push(InjectKeyOp::KeyDown(target));
                ops.push(InjectKeyOp::KeyUp(target));
                for &m in mod_specs.iter().rev() {
                    ops.push(InjectKeyOp::KeyUp(m));
                }
                EngineEffect::SuppressAndEmit(ops)
            }
            RemapAction::Macro {
                steps,
                play,
                repeat_count,
            } => {
                if *play == MacroPlayMode::Toggle {
                    if let Some(existing_id) = self.toggled_macros.remove(&rule.id) {
                        return EngineEffect::SuppressAndStopMacro(existing_id);
                    }
                    let run_id = self.alloc_run_id();
                    self.toggled_macros.insert(rule.id.clone(), run_id);
                    return EngineEffect::SuppressAndStartMacro {
                        run_id,
                        steps: steps.clone(),
                        play: MacroPlayMode::Toggle,
                        repeat_count: 1,
                    };
                }
                let run_id = self.alloc_run_id();
                EngineEffect::SuppressAndStartMacro {
                    run_id,
                    steps: steps.clone(),
                    play: if *play == MacroPlayMode::WhileHeld {
                        MacroPlayMode::Once
                    } else {
                        *play
                    },
                    repeat_count: *repeat_count,
                }
            }
            RemapAction::LayerHold {
                tap_vk,
                tap_scan_code,
                tap_extended,
                ..
            } => {
                if let Some(vk) = tap_vk.filter(|&v| v != 0) {
                    let tap = resolve_spec(vk, *tap_scan_code, *tap_extended);
                    EngineEffect::SuppressAndEmit(vec![
                        InjectKeyOp::KeyDown(tap),
                        InjectKeyOp::KeyUp(tap),
                    ])
                } else {
                    EngineEffect::SuppressAndEmit(Vec::new())
                }
            }
            RemapAction::Script { script_id } => EngineEffect::SuppressAndRunScript {
                script_id: script_id.clone(),
                device_vid_pid: orig_event.device_vid_pid.clone(),
                app_exe: orig_event.app_exe.clone(),
            },
        }
    }

    fn handle_key_up(&mut self, phys: PhysicalKey, now_ms: u64) -> EngineEffect {
        let Some(active) = self.active_presses.remove(&phys) else {
            return EngineEffect::PassThrough;
        };
        match active {
            ActivePress::Passthrough => EngineEffect::PassThrough,
            ActivePress::Key(spec) => {
                EngineEffect::SuppressAndEmit(vec![InjectKeyOp::KeyUp(spec)])
            }
            ActivePress::Combo { mods, target } => {
                let mut ops = Vec::with_capacity(mods.len() + 1);
                ops.push(InjectKeyOp::KeyUp(target));
                for &m in mods.iter().rev() {
                    ops.push(InjectKeyOp::KeyUp(m));
                }
                EngineEffect::SuppressAndEmit(ops)
            }
            ActivePress::LayerHold {
                layer,
                tap_spec,
                used_other_key,
            } => {
                if let Some(pos) = self.layer_stack.iter().rposition(|entry| entry == &layer) {
                    self.layer_stack.remove(pos);
                }
                if !used_other_key {
                    if let Some(tap) = tap_spec {
                        return EngineEffect::SuppressAndEmit(vec![
                            InjectKeyOp::KeyDown(tap),
                            InjectKeyOp::KeyUp(tap),
                        ]);
                    }
                }
                EngineEffect::SuppressAndEmit(Vec::new())
            }
            ActivePress::PendingTrigger {
                event,
                down_ms,
                press_rule,
                double_tap_rule,
                hold_rule,
            } => {
                let elapsed = now_ms.saturating_sub(down_ms);
                if let Some(hr) = hold_rule {
                    if elapsed >= u64::from(hr.trigger.timing()) {
                        return self.tap_rule(&hr, &event);
                    }
                }
                if let Some(dtr) = double_tap_rule {
                    let window_ms = u64::from(dtr.trigger.timing());
                    if elapsed <= window_ms {
                        self.awaiting_double_tap = Some(PendingDoubleTap {
                            phys,
                            event,
                            first_down_ms: down_ms,
                            window_ms,
                            press_rule,
                            double_tap_rule: dtr,
                        });
                        return EngineEffect::SuppressAndEmit(Vec::new());
                    }
                }
                self.flush_deferred_tap(press_rule.as_ref(), &event)
            }
            ActivePress::MacroHeld(run_id) => EngineEffect::SuppressAndStopMacro(run_id),
            ActivePress::MacroOrScript => EngineEffect::SuppressAndEmit(Vec::new()),
        }
    }

    /// Releases every synthetically held key/button, stops looping macros, and clears active layer state.
    pub fn release_all(&mut self) -> ReleaseState {
        let mut ops = Vec::new();
        let mut stop_macros = Vec::new();
        for active in self.active_presses.values() {
            match active {
                ActivePress::Key(spec) => ops.push(InjectKeyOp::KeyUp(*spec)),
                ActivePress::Combo { mods, target } => {
                    ops.push(InjectKeyOp::KeyUp(*target));
                    for &m in mods.iter().rev() {
                        ops.push(InjectKeyOp::KeyUp(m));
                    }
                }
                ActivePress::MacroHeld(run_id) => stop_macros.push(*run_id),
                ActivePress::Passthrough
                | ActivePress::LayerHold { .. }
                | ActivePress::PendingTrigger { .. }
                | ActivePress::MacroOrScript => {}
            }
        }
        for run_id in self.toggled_macros.values() {
            stop_macros.push(*run_id);
        }
        self.toggled_macros.clear();
        self.awaiting_double_tap = None;
        self.queued_effects.clear();
        self.active_presses.clear();
        self.layer_stack.clear();
        self.modifiers = ModifierState::default();
        ReleaseState { ops, stop_macros }
    }

    fn matches_kill_shortcut(&self, vk: u16) -> bool {
        let kill = self.config.kill_shortcut;
        if kill.vk == 0 || vk != kill.vk {
            return false;
        }
        (!kill.ctrl || self.modifiers.ctrl)
            && (!kill.alt || self.modifiers.alt)
            && (!kill.shift || self.modifiers.shift)
    }

    fn match_rules(&self, event: &KeyInputEvent) -> MatchedSet {
        let mut candidates: Vec<(u8, usize, &RemapProfile)> = self
            .config
            .profiles
            .iter()
            .enumerate()
            .filter_map(|(idx, profile)| {
                profile_specificity(profile, event).map(|score| (score, idx, profile))
            })
            .collect();
        candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        let mut best: Vec<((usize, u8, u8), usize, &RemapRule)> = Vec::new();
        let layer_count = self.layer_stack.len();
        for (layer_idx, layer) in self
            .layer_stack
            .iter()
            .rev()
            .map(|s| Some(s.as_str()))
            .chain(std::iter::once(None))
            .enumerate()
        {
            let layer_rank = layer_count + 1 - layer_idx;
            for &(prof_score, _, profile) in &candidates {
                for (r_idx, rule) in profile.rules.iter().enumerate() {
                    if rule_matches(rule, event, layer, &self.modifiers) {
                        let mod_count = rule.trigger.modifiers.count();
                        best.push(((layer_rank, prof_score, mod_count), r_idx, rule));
                    }
                }
            }
        }

        if best.is_empty() {
            return MatchedSet {
                press: None,
                double_tap: None,
                hold: None,
            };
        }

        best.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let top_tier = best[0].0;
        let mut out = MatchedSet {
            press: None,
            double_tap: None,
            hold: None,
        };
        for &(tier, _, rule) in &best {
            if tier != top_tier {
                break;
            }
            match rule.trigger.mode {
                TriggerMode::Press if out.press.is_none() => out.press = Some(rule.clone()),
                TriggerMode::DoubleTap if out.double_tap.is_none() => {
                    out.double_tap = Some(rule.clone())
                }
                TriggerMode::Hold if out.hold.is_none() => out.hold = Some(rule.clone()),
                _ => {}
            }
        }
        out
    }
}

fn profile_specificity(profile: &RemapProfile, event: &KeyInputEvent) -> Option<u8> {
    if !profile.enabled {
        return None;
    }
    let device_score = match profile.device_vid_pid.as_deref() {
        Some(expected) => {
            let actual = event.device_vid_pid.as_deref()?;
            if !expected.eq_ignore_ascii_case(actual) {
                return None;
            }
            2
        }
        None => 0,
    };
    let app_score = match profile.app_exe.as_deref() {
        Some(expected) => {
            let actual = event.app_exe.as_deref()?;
            if !expected.eq_ignore_ascii_case(actual) {
                return None;
            }
            1
        }
        None => 0,
    };
    Some(device_score + app_score)
}

fn rule_matches(
    rule: &RemapRule,
    event: &KeyInputEvent,
    active_layer: Option<&str>,
    modifiers: &ModifierState,
) -> bool {
    if !rule.enabled || rule.trigger.vk != event.vk {
        return false;
    }
    if is_unsafe_left_click_trigger(&rule.trigger) {
        return false;
    }
    let req = rule.trigger.modifiers;
    if (req.ctrl && !modifiers.ctrl)
        || (req.alt && !modifiers.alt)
        || (req.shift && !modifiers.shift)
        || (req.win && !modifiers.win)
    {
        return false;
    }
    let rule_layer = rule
        .trigger
        .layer
        .as_deref()
        .filter(|l| !l.trim().is_empty() && !l.eq_ignore_ascii_case("base"));
    if rule_layer != active_layer {
        return false;
    }
    if let Some(scan_code) = rule.trigger.scan_code {
        if scan_code != 0 && scan_code != event.scan_code {
            return false;
        }
    }
    if let Some(extended) = rule.trigger.extended {
        if extended != event.extended {
            return false;
        }
    }
    true
}

fn resolve_spec(vk: u16, scan_code: Option<u16>, extended: bool) -> KeySpec {
    if is_mouse_vk(vk) {
        return KeySpec::new(vk, 0, false);
    }
    let (default_sc, default_ext) = default_scan_code(vk);
    KeySpec::new(
        vk,
        scan_code.filter(|&sc| sc != 0).unwrap_or(default_sc),
        extended || default_ext,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_remap::config::{KeyPattern, KillShortcut, TriggerModifiers};
    use crate::input_remap::keycodes::{
        VK_CAPITAL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_PAUSE,
    };
    use crate::input_remap::mouse::{MouseButton, VK_LBUTTON, VK_XBUTTON2};

    fn key_event(
        vk: u16,
        is_down: bool,
        device: Option<&str>,
        app: Option<&str>,
    ) -> KeyInputEvent {
        let (scan_code, extended) = default_scan_code(vk);
        KeyInputEvent {
            vk,
            scan_code,
            extended,
            is_down,
            device_vid_pid: device.map(str::to_string),
            app_exe: app.map(str::to_string),
        }
    }

    fn base_rule(id: &str, vk: u16, action: RemapAction) -> RemapRule {
        RemapRule {
            id: id.into(),
            enabled: true,
            trigger: KeyPattern {
                vk,
                scan_code: None,
                extended: None,
                label: String::new(),
                layer: None,
                ..Default::default()
            },
            action,
        }
    }

    #[test]
    fn disabled_engine_passes_everything_through() {
        let mut engine = RemapEngine::new(InputRemapConfig::default());
        assert_eq!(
            engine.handle_event(&key_event(VK_CAPITAL, true, Some("1A2C:4FE8"), None)),
            EngineEffect::PassThrough
        );
    }

    #[test]
    fn device_and_app_specificity_selects_narrowest_profile() {
        let cfg = InputRemapConfig {
            enabled: true,
            profiles: vec![
                RemapProfile {
                    id: "global".into(),
                    name: "Global".into(),
                    enabled: true,
                    device_vid_pid: None,
                    app_exe: None,
                    rules: vec![base_rule(
                        "r1",
                        VK_CAPITAL,
                        RemapAction::Key {
                            vk: VK_ESCAPE,
                            scan_code: None,
                            extended: false,
                            label: "Esc".into(),
                        },
                    )],
                },
                RemapProfile {
                    id: "vscode-kb".into(),
                    name: "VS Code on 1A2C".into(),
                    enabled: true,
                    device_vid_pid: Some("1A2C:4FE8".into()),
                    app_exe: Some("code.exe".into()),
                    rules: vec![base_rule(
                        "r2",
                        VK_CAPITAL,
                        RemapAction::Key {
                            vk: VK_LCONTROL,
                            scan_code: None,
                            extended: false,
                            label: "LCtrl".into(),
                        },
                    )],
                },
            ],
            ..Default::default()
        };
        let mut engine = RemapEngine::new(cfg);

        // In notepad, global profile wins (CapsLock -> Esc).
        let eff = engine.handle_event(&key_event(
            VK_CAPITAL,
            true,
            Some("1A2C:4FE8"),
            Some("notepad.exe"),
        ));
        assert!(matches!(
            eff,
            EngineEffect::SuppressAndEmit(ref ops)
                if ops == &[InjectKeyOp::KeyDown(KeySpec::new(VK_ESCAPE, 0x01, false))]
        ));
        // Even if app switches before key-up, releasing CapsLock releases Esc (no stuck key).
        let up = engine.handle_event(&key_event(
            VK_CAPITAL,
            false,
            Some("1A2C:4FE8"),
            Some("code.exe"),
        ));
        assert!(matches!(
            up,
            EngineEffect::SuppressAndEmit(ref ops)
                if ops == &[InjectKeyOp::KeyUp(KeySpec::new(VK_ESCAPE, 0x01, false))]
        ));

        // Fresh press inside code.exe on 1A2C:4FE8 picks the specific profile (CapsLock -> LCtrl).
        let eff2 = engine.handle_event(&key_event(
            VK_CAPITAL,
            true,
            Some("1A2C:4FE8"),
            Some("code.exe"),
        ));
        assert!(matches!(
            eff2,
            EngineEffect::SuppressAndEmit(ref ops)
                if ops == &[InjectKeyOp::KeyDown(KeySpec::new(VK_LCONTROL, 0x1D, false))]
        ));
    }

    #[test]
    fn combo_press_and_release_unwinds_modifiers_in_reverse() {
        let cfg = InputRemapConfig {
            enabled: true,
            profiles: vec![RemapProfile {
                id: "p1".into(),
                name: "Combos".into(),
                enabled: true,
                device_vid_pid: None,
                app_exe: None,
                rules: vec![base_rule(
                    "c1",
                    0x7C, // F13
                    RemapAction::Combo {
                        modifiers: vec![VK_LCONTROL, VK_LSHIFT],
                        vk: b'V' as u16,
                        scan_code: None,
                        extended: false,
                        label: "Ctrl+Shift+V".into(),
                    },
                )],
            }],
            ..Default::default()
        };
        let mut engine = RemapEngine::new(cfg);

        let down = engine.handle_event(&key_event(0x7C, true, None, None));
        assert_eq!(
            down,
            EngineEffect::SuppressAndEmit(vec![
                InjectKeyOp::KeyDown(KeySpec::new(VK_LCONTROL, 0x1D, false)),
                InjectKeyOp::KeyDown(KeySpec::new(VK_LSHIFT, 0x2A, false)),
                InjectKeyOp::KeyDown(KeySpec::new(b'V' as u16, 0x2F, false)),
            ])
        );
        let up = engine.handle_event(&key_event(0x7C, false, None, None));
        assert_eq!(
            up,
            EngineEffect::SuppressAndEmit(vec![
                InjectKeyOp::KeyUp(KeySpec::new(b'V' as u16, 0x2F, false)),
                InjectKeyOp::KeyUp(KeySpec::new(VK_LSHIFT, 0x2A, false)),
                InjectKeyOp::KeyUp(KeySpec::new(VK_LCONTROL, 0x1D, false)),
            ])
        );
    }

    #[test]
    fn layer_hold_supports_tap_fallback_and_prevents_stuck_keys() {
        let cfg = InputRemapConfig {
            enabled: true,
            profiles: vec![RemapProfile {
                id: "layers".into(),
                name: "Nav".into(),
                enabled: true,
                device_vid_pid: None,
                app_exe: None,
                rules: vec![
                    base_rule(
                        "lh",
                        VK_CAPITAL,
                        RemapAction::LayerHold {
                            layer: "nav".into(),
                            tap_vk: Some(VK_ESCAPE),
                            tap_scan_code: None,
                            tap_extended: false,
                            tap_label: Some("Esc".into()),
                        },
                    ),
                    RemapRule {
                        id: "nav-h".into(),
                        enabled: true,
                        trigger: KeyPattern {
                            vk: b'H' as u16,
                            scan_code: None,
                            extended: None,
                            label: "H".into(),
                            layer: Some("nav".into()),
                            ..Default::default()
                        },
                        action: RemapAction::Key {
                            vk: 0x25, // Left arrow
                            scan_code: None,
                            extended: true,
                            label: "Left".into(),
                        },
                    },
                ],
            }],
            ..Default::default()
        };
        let mut engine = RemapEngine::new(cfg);

        // Quick tap on CapsLock -> taps Esc.
        assert_eq!(
            engine.handle_event(&key_event(VK_CAPITAL, true, None, None)),
            EngineEffect::SuppressAndEmit(vec![])
        );
        assert_eq!(engine.active_layers(), &["nav"]);
        assert_eq!(
            engine.handle_event(&key_event(VK_CAPITAL, false, None, None)),
            EngineEffect::SuppressAndEmit(vec![
                InjectKeyOp::KeyDown(KeySpec::new(VK_ESCAPE, 0x01, false)),
                InjectKeyOp::KeyUp(KeySpec::new(VK_ESCAPE, 0x01, false)),
            ])
        );
        assert!(engine.active_layers().is_empty());

        // Hold CapsLock, press H (-> Left), release CapsLock FIRST, then release H -> still releases Left!
        engine.handle_event(&key_event(VK_CAPITAL, true, None, None));
        assert_eq!(
            engine.handle_event(&key_event(b'H' as u16, true, None, None)),
            EngineEffect::SuppressAndEmit(vec![InjectKeyOp::KeyDown(KeySpec::new(
                0x25, 0x4B, true
            ))])
        );
        // Releasing CapsLock after using H must NOT tap Escape.
        assert_eq!(
            engine.handle_event(&key_event(VK_CAPITAL, false, None, None)),
            EngineEffect::SuppressAndEmit(vec![])
        );
        // Releasing H after layer popped still emits KeyUp(Left)!
        assert_eq!(
            engine.handle_event(&key_event(b'H' as u16, false, None, None)),
            EngineEffect::SuppressAndEmit(vec![InjectKeyOp::KeyUp(KeySpec::new(0x25, 0x4B, true))])
        );
    }

    #[test]
    fn kill_shortcut_disables_engine_and_releases_held_keys() {
        let cfg = InputRemapConfig {
            enabled: true,
            kill_shortcut: KillShortcut::default(),
            profiles: vec![RemapProfile {
                id: "p1".into(),
                name: "Test".into(),
                enabled: true,
                device_vid_pid: None,
                app_exe: None,
                rules: vec![base_rule(
                    "r1",
                    b'A' as u16,
                    RemapAction::Key {
                        vk: b'B' as u16,
                        scan_code: None,
                        extended: false,
                        label: "B".into(),
                    },
                )],
            }],
            ..Default::default()
        };
        let mut engine = RemapEngine::new(cfg);
        engine.handle_event(&key_event(b'A' as u16, true, None, None));
        engine.handle_event(&key_event(VK_LCONTROL, true, None, None));
        engine.handle_event(&key_event(VK_LMENU, true, None, None));
        let effect = engine.handle_event(&key_event(VK_PAUSE, true, None, None));
        assert!(matches!(
            effect,
            EngineEffect::KillAll { ref release_ops, .. }
                if release_ops == &[InjectKeyOp::KeyUp(KeySpec::new(b'B' as u16, 0x30, false))]
        ));
        assert!(!engine.config().enabled);
    }

    #[test]
    fn double_tap_and_hold_trigger_timings_work() {
        let cfg = InputRemapConfig {
            enabled: true,
            profiles: vec![RemapProfile {
                id: "p1".into(),
                name: "Mouse Triggers".into(),
                enabled: true,
                rules: vec![
                    RemapRule {
                        id: "dbl".into(),
                        enabled: true,
                        trigger: KeyPattern {
                            vk: VK_XBUTTON2,
                            mode: TriggerMode::DoubleTap,
                            timing_ms: Some(250),
                            ..Default::default()
                        },
                        action: RemapAction::Macro {
                            steps: vec![MacroStep::MouseDoubleClick { button: MouseButton::Left }],
                            play: MacroPlayMode::Once,
                            repeat_count: 1,
                        },
                    },
                    RemapRule {
                        id: "hold".into(),
                        enabled: true,
                        trigger: KeyPattern {
                            vk: VK_XBUTTON2,
                            mode: TriggerMode::Hold,
                            timing_ms: Some(400),
                            ..Default::default()
                        },
                        action: RemapAction::Key {
                            vk: VK_ESCAPE,
                            scan_code: None,
                            extended: false,
                            label: "Esc".into(),
                        },
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut engine = RemapEngine::new(cfg);

        // Quick double-tap within 250 ms fires DoubleTap macro.
        assert_eq!(engine.handle_event_at(&key_event(VK_XBUTTON2, true, None, None), 0), EngineEffect::SuppressAndEmit(vec![]));
        assert_eq!(engine.handle_event_at(&key_event(VK_XBUTTON2, false, None, None), 50), EngineEffect::SuppressAndEmit(vec![]));
        assert!(matches!(
            engine.handle_event_at(&key_event(VK_XBUTTON2, true, None, None), 180),
            EngineEffect::SuppressAndStartMacro { play: MacroPlayMode::Once, .. }
        ));
        assert_eq!(engine.handle_event_at(&key_event(VK_XBUTTON2, false, None, None), 220), EngineEffect::SuppressAndEmit(vec![]));

        // Single tap that times out at 300 ms flushes original X2 tap.
        assert_eq!(engine.handle_event_at(&key_event(VK_XBUTTON2, true, None, None), 1000), EngineEffect::SuppressAndEmit(vec![]));
        assert_eq!(engine.handle_event_at(&key_event(VK_XBUTTON2, false, None, None), 1040), EngineEffect::SuppressAndEmit(vec![]));
        let flushed = engine.tick(1300);
        assert_eq!(
            flushed,
            vec![EngineEffect::SuppressAndEmit(vec![
                InjectKeyOp::KeyDown(KeySpec::new(VK_XBUTTON2, 0, false)),
                InjectKeyOp::KeyUp(KeySpec::new(VK_XBUTTON2, 0, false)),
            ])]
        );

        // Hold >= 400 ms fires Hold rule via tick while still held, then releases on up.
        assert_eq!(engine.handle_event_at(&key_event(VK_XBUTTON2, true, None, None), 2000), EngineEffect::SuppressAndEmit(vec![]));
        assert!(engine.tick(2300).is_empty());
        assert_eq!(
            engine.tick(2450),
            vec![EngineEffect::SuppressAndEmit(vec![InjectKeyOp::KeyDown(KeySpec::new(VK_ESCAPE, 0x01, false))])]
        );
        assert_eq!(
            engine.handle_event_at(&key_event(VK_XBUTTON2, false, None, None), 2600),
            EngineEffect::SuppressAndEmit(vec![InjectKeyOp::KeyUp(KeySpec::new(VK_ESCAPE, 0x01, false))])
        );
    }

    #[test]
    fn modifier_chord_specificity_and_left_click_safety_hold() {
        let cfg = InputRemapConfig {
            enabled: true,
            profiles: vec![RemapProfile {
                id: "p1".into(),
                name: "Chords".into(),
                enabled: true,
                rules: vec![
                    // Unsafe bare left click injected by hand must never match.
                    base_rule(
                        "unsafe-lbtn",
                        VK_LBUTTON,
                        RemapAction::Key { vk: VK_ESCAPE, scan_code: None, extended: false, label: "Esc".into() },
                    ),
                    // Safe Ctrl+Shift+LButton chord works.
                    RemapRule {
                        id: "safe-lbtn".into(),
                        enabled: true,
                        trigger: KeyPattern {
                            vk: VK_LBUTTON,
                            modifiers: TriggerModifiers { ctrl: true, shift: true, ..Default::default() },
                            ..Default::default()
                        },
                        action: RemapAction::Key { vk: VK_ESCAPE, scan_code: None, extended: false, label: "Esc".into() },
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut engine = RemapEngine::new(cfg);

        // Bare left click always passes through.
        assert_eq!(engine.handle_event_at(&key_event(VK_LBUTTON, true, None, None), 0), EngineEffect::PassThrough);
        assert_eq!(engine.handle_event_at(&key_event(VK_LBUTTON, false, None, None), 10), EngineEffect::PassThrough);

        // With Ctrl+Shift held, Ctrl+Shift+LButton matches.
        engine.handle_event_at(&key_event(VK_LCONTROL, true, None, None), 20);
        engine.handle_event_at(&key_event(VK_LSHIFT, true, None, None), 30);
        assert!(matches!(
            engine.handle_event_at(&key_event(VK_LBUTTON, true, None, None), 40),
            EngineEffect::SuppressAndEmit(ref ops) if ops == &[InjectKeyOp::KeyDown(KeySpec::new(VK_ESCAPE, 0x01, false))]
        ));
    }

    #[test]
    fn while_held_and_toggle_macros_stop_cleanly() {
        let cfg = InputRemapConfig {
            enabled: true,
            profiles: vec![RemapProfile {
                id: "p1".into(),
                name: "Loops".into(),
                enabled: true,
                rules: vec![
                    base_rule(
                        "held",
                        b'A' as u16,
                        RemapAction::Macro {
                            steps: vec![MacroStep::KeyTap { vk: b'B' as u16, scan_code: None, extended: false, label: "B".into() }],
                            play: MacroPlayMode::WhileHeld,
                            repeat_count: 1,
                        },
                    ),
                    base_rule(
                        "tog",
                        b'C' as u16,
                        RemapAction::Macro {
                            steps: vec![MacroStep::MouseClick { button: MouseButton::Left }],
                            play: MacroPlayMode::Toggle,
                            repeat_count: 1,
                        },
                    ),
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut engine = RemapEngine::new(cfg);

        let start_held = engine.handle_event_at(&key_event(b'A' as u16, true, None, None), 0);
        let held_id = match start_held {
            EngineEffect::SuppressAndStartMacro { run_id, play: MacroPlayMode::WhileHeld, .. } => run_id,
            other => panic!("expected WhileHeld start, got {other:?}"),
        };
        assert_eq!(
            engine.handle_event_at(&key_event(b'A' as u16, false, None, None), 100),
            EngineEffect::SuppressAndStopMacro(held_id)
        );

        let start_tog = engine.handle_event_at(&key_event(b'C' as u16, true, None, None), 200);
        let tog_id = match start_tog {
            EngineEffect::SuppressAndStartMacro { run_id, play: MacroPlayMode::Toggle, .. } => run_id,
            other => panic!("expected Toggle start, got {other:?}"),
        };
        engine.handle_event_at(&key_event(b'C' as u16, false, None, None), 220);
        assert_eq!(
            engine.handle_event_at(&key_event(b'C' as u16, true, None, None), 300),
            EngineEffect::SuppressAndStopMacro(tog_id)
        );
    }
}
