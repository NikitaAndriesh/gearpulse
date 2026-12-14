//! Sandboxed Rhai script runner and off-hook macro executor.
//!
//! All delays (`MacroStep::Delay`, `sleep_ms`) and Rhai evaluations run on a
//! dedicated worker thread, never on the Windows `WH_KEYBOARD_LL` hook thread.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use rhai::{Engine, Scope, AST};

use super::config::{
    MacroPlayMode, MacroStep, RemapScript, MAX_MACRO_REPEAT, MAX_MACRO_STEP_DELAY_MS,
    MAX_MACRO_TOTAL_DELAY_MS, MAX_MOUSE_MOVE, MAX_WHEEL_NOTCHES,
};
use super::keycodes::{default_scan_code, parse_combo, parse_key_name, KeySpec};
use super::mouse::{MouseButton, MouseOp, WHEEL_DELTA};

pub const DEFAULT_MAX_OPERATIONS: u64 = 50_000;
pub const DEFAULT_TIMEOUT_MS: u64 = 2_000;
pub const MAX_SCRIPT_SLEEP_MS: u64 = 2_000;
pub const MAX_TEXT_LEN: usize = 1_024;
pub const MAX_LOG_LINES: usize = 64;

#[derive(Clone, Debug)]
pub struct ScriptLimits {
    pub max_operations: u64,
    pub max_duration: Duration,
}

impl Default for ScriptLimits {
    fn default() -> Self {
        Self {
            max_operations: DEFAULT_MAX_OPERATIONS,
            max_duration: Duration::from_millis(DEFAULT_TIMEOUT_MS),
        }
    }
}

#[derive(Clone, Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptTestResult {
    pub ok: bool,
    pub error: Option<String>,
    pub actions: Vec<String>,
    pub logs: Vec<String>,
    pub elapsed_ms: u64,
}

/// Abstracts OS key/mouse/text injection so unit tests and UI dry-runs never press real inputs.
pub trait ActionSink: Send + Sync {
    fn key_down(&self, spec: KeySpec);
    fn key_up(&self, spec: KeySpec);
    fn mouse_op(&self, op: MouseOp);
    fn type_text(&self, text: &str);
    fn sleep(&self, duration: Duration, cancel: &AtomicBool) -> bool;
}

/// Dry-run sink used by unit tests and the UI "Test Script" sandbox button.
#[derive(Default)]
pub struct DryRunSink {
    pub actions: Mutex<Vec<String>>,
    pub total_sleep_ms: Mutex<u64>,
}

impl ActionSink for DryRunSink {
    fn key_down(&self, spec: KeySpec) {
        self.actions
            .lock()
            .unwrap()
            .push(format!("down:VK_{:02X}", spec.vk));
    }

    fn key_up(&self, spec: KeySpec) {
        self.actions
            .lock()
            .unwrap()
            .push(format!("up:VK_{:02X}", spec.vk));
    }

    fn mouse_op(&self, op: MouseOp) {
        let entry = match op {
            MouseOp::Button { button, down } => format!(
                "mouse:{}:{}",
                if down { "down" } else { "up" },
                button.name()
            ),
            MouseOp::Wheel { delta, horizontal } => format!(
                "mouse:wheel:{}:{}",
                if horizontal { "H" } else { "V" },
                delta
            ),
            MouseOp::Move { dx, dy } => format!("mouse:move:{dx},{dy}"),
        };
        self.actions.lock().unwrap().push(entry);
    }

    fn type_text(&self, text: &str) {
        self.actions.lock().unwrap().push(format!("text:{text}"));
    }

    fn sleep(&self, duration: Duration, cancel: &AtomicBool) -> bool {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let ms = duration.as_millis() as u64;
        *self.total_sleep_ms.lock().unwrap() += ms;
        self.actions.lock().unwrap().push(format!("sleep:{ms}ms"));
        true
    }
}

/// Executes a macro sequence with bounded step/total delays and immediate cancellation.
pub fn execute_macro(
    steps: &[MacroStep],
    sink: &dyn ActionSink,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let mut total_delay = 0u64;
    for step in steps {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        match step {
            MacroStep::KeyDown {
                vk,
                scan_code,
                extended,
                ..
            } => {
                let spec = resolve_macro_key(*vk, *scan_code, *extended);
                sink.key_down(spec);
            }
            MacroStep::KeyUp {
                vk,
                scan_code,
                extended,
                ..
            } => {
                let spec = resolve_macro_key(*vk, *scan_code, *extended);
                sink.key_up(spec);
            }
            MacroStep::KeyTap {
                vk,
                scan_code,
                extended,
                ..
            } => {
                let spec = resolve_macro_key(*vk, *scan_code, *extended);
                sink.key_down(spec);
                sink.key_up(spec);
            }
            MacroStep::Delay { ms } => {
                let bounded = (*ms).min(MAX_MACRO_STEP_DELAY_MS);
                total_delay = total_delay.saturating_add(bounded);
                if total_delay > MAX_MACRO_TOTAL_DELAY_MS {
                    return Err("Macro delay budget exceeded.".to_string());
                }
                if !sink.sleep(Duration::from_millis(bounded), cancel) {
                    return Ok(());
                }
            }
            MacroStep::Text { text } => {
                let clipped: String = text.chars().take(MAX_TEXT_LEN).collect();
                if !clipped.is_empty() {
                    sink.type_text(&clipped);
                }
            }
            MacroStep::MouseDown { button } => {
                sink.mouse_op(MouseOp::Button {
                    button: *button,
                    down: true,
                });
            }
            MacroStep::MouseUp { button } => {
                sink.mouse_op(MouseOp::Button {
                    button: *button,
                    down: false,
                });
            }
            MacroStep::MouseClick { button } => {
                sink.mouse_op(MouseOp::Button {
                    button: *button,
                    down: true,
                });
                sink.mouse_op(MouseOp::Button {
                    button: *button,
                    down: false,
                });
            }
            MacroStep::MouseDoubleClick { button } => {
                for _ in 0..2 {
                    if cancel.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    sink.mouse_op(MouseOp::Button {
                        button: *button,
                        down: true,
                    });
                    sink.mouse_op(MouseOp::Button {
                        button: *button,
                        down: false,
                    });
                }
            }
            MacroStep::Wheel {
                notches,
                horizontal,
            } => {
                let clamped = (*notches).clamp(-MAX_WHEEL_NOTCHES, MAX_WHEEL_NOTCHES);
                if clamped != 0 {
                    sink.mouse_op(MouseOp::Wheel {
                        delta: clamped * WHEEL_DELTA,
                        horizontal: *horizontal,
                    });
                }
            }
            MacroStep::MouseMove { dx, dy } => {
                let clamped_dx = (*dx).clamp(-MAX_MOUSE_MOVE, MAX_MOUSE_MOVE);
                let clamped_dy = (*dy).clamp(-MAX_MOUSE_MOVE, MAX_MOUSE_MOVE);
                if clamped_dx != 0 || clamped_dy != 0 {
                    sink.mouse_op(MouseOp::Move {
                        dx: clamped_dx,
                        dy: clamped_dy,
                    });
                }
            }
        }
    }
    Ok(())
}

/// Executes a macro according to its play mode (`Once`, `Repeat`, `WhileHeld`, `Toggle`).
pub fn execute_macro_with_mode(
    steps: &[MacroStep],
    play: MacroPlayMode,
    repeat_count: u32,
    min_loop_gap: Duration,
    sink: &dyn ActionSink,
    cancel: &AtomicBool,
) -> Result<(), String> {
    if steps.is_empty() {
        return Ok(());
    }
    let has_delay = steps.iter().any(|s| matches!(s, MacroStep::Delay { ms } if *ms >= 5));
    match play {
        MacroPlayMode::Once => execute_macro(steps, sink, cancel),
        MacroPlayMode::Repeat => {
            let count = repeat_count.clamp(1, MAX_MACRO_REPEAT);
            for idx in 0..count {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                execute_macro(steps, sink, cancel)?;
                if idx + 1 < count && !has_delay && !min_loop_gap.is_zero() {
                    if !sink.sleep(min_loop_gap, cancel) {
                        break;
                    }
                }
            }
            Ok(())
        }
        MacroPlayMode::WhileHeld | MacroPlayMode::Toggle => {
            while !cancel.load(Ordering::Relaxed) {
                execute_macro(steps, sink, cancel)?;
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if !has_delay && !min_loop_gap.is_zero() {
                    if !sink.sleep(min_loop_gap, cancel) {
                        break;
                    }
                }
            }
            Ok(())
        }
    }
}

fn resolve_macro_key(vk: u16, scan_code: Option<u16>, extended: bool) -> KeySpec {
    let (default_sc, default_ext) = default_scan_code(vk);
    KeySpec::new(
        vk,
        scan_code.filter(|&sc| sc != 0).unwrap_or(default_sc),
        extended || default_ext,
    )
}

/// Compiles a script using the sandboxed Rhai engine to verify syntax ahead of time.
pub fn compile_script(code: &str) -> Result<AST, String> {
    let engine = build_base_engine(ScriptLimits::default());
    engine.compile(code).map_err(|err| err.to_string())
}

/// Runs a Rhai script inside strict CPU/time/memory limits against `sink`.
pub fn run_script(
    code: &str,
    active_app: &str,
    active_device: &str,
    limits: ScriptLimits,
    sink: Arc<dyn ActionSink>,
    cancel: Arc<AtomicBool>,
) -> ScriptTestResult {
    let started = Instant::now();
    let logs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let mut engine = build_base_engine(limits.clone());

    let deadline = started + limits.max_duration;
    let cancel_progress = Arc::clone(&cancel);
    engine.on_progress(move |_| {
        if cancel_progress.load(Ordering::Relaxed) {
            return Some(rhai::Dynamic::from("Script cancelled"));
        }
        if Instant::now() > deadline {
            return Some(rhai::Dynamic::from("Script execution time limit exceeded"));
        }
        None
    });

    register_api(&mut engine, active_app, active_device, sink, cancel, Arc::clone(&logs));

    let mut scope = Scope::new();
    match engine.eval_with_scope::<()>(&mut scope, code) {
        Ok(()) => ScriptTestResult {
            ok: true,
            error: None,
            actions: Vec::new(),
            logs: logs.lock().unwrap().clone(),
            elapsed_ms: started.elapsed().as_millis() as u64,
        },
        Err(err) => ScriptTestResult {
            ok: false,
            error: Some(err.to_string()),
            actions: Vec::new(),
            logs: logs.lock().unwrap().clone(),
            elapsed_ms: started.elapsed().as_millis() as u64,
        },
    }
}

/// Evaluates a script against a `DryRunSink` (for UI preview and verification).
pub fn dry_run_script(code: &str, active_app: &str, active_device: &str) -> ScriptTestResult {
    let sink = Arc::new(DryRunSink::default());
    let cancel = Arc::new(AtomicBool::new(false));
    let mut result = run_script(
        code,
        active_app,
        active_device,
        ScriptLimits::default(),
        Arc::clone(&sink) as Arc<dyn ActionSink>,
        cancel,
    );
    result.actions = sink.actions.lock().unwrap().clone();
    result
}

/// Precompiles all configured scripts, returning `(script_id -> AST)` or first error.
pub fn compile_all(scripts: &[RemapScript]) -> Result<std::collections::HashMap<String, AST>, String> {
    let mut map = std::collections::HashMap::with_capacity(scripts.len());
    for script in scripts {
        let ast = compile_script(&script.code)
            .map_err(|err| format!("Script '{}' error: {err}", script.name))?;
        map.insert(script.id.clone(), ast);
    }
    Ok(map)
}

fn build_base_engine(limits: ScriptLimits) -> Engine {
    let mut engine = Engine::new();
    engine.set_max_operations(limits.max_operations);
    engine.set_max_expr_depths(32, 16);
    engine.set_max_call_levels(16);
    engine.set_max_string_size(4096);
    engine.set_max_array_size(512);
    engine.set_max_map_size(256);
    engine.disable_symbol("eval");
    engine
}

fn register_api(
    engine: &mut Engine,
    active_app: &str,
    active_device: &str,
    sink: Arc<dyn ActionSink>,
    cancel: Arc<AtomicBool>,
    logs: Arc<Mutex<Vec<String>>>,
) {
    let app_str = active_app.to_string();
    engine.register_fn("active_app", move || app_str.clone());

    let dev_str = active_device.to_string();
    engine.register_fn("active_device", move || dev_str.clone());

    let log_buf = Arc::clone(&logs);
    engine.register_fn("log", move |msg: &str| {
        let mut guard = log_buf.lock().unwrap();
        if guard.len() < MAX_LOG_LINES {
            guard.push(msg.chars().take(256).collect());
        }
    });

    let sink_tap = Arc::clone(&sink);
    engine.register_fn("tap", move |name: &str| -> Result<(), Box<rhai::EvalAltResult>> {
        let spec = parse_key_name(name)
            .ok_or_else(|| format!("Unknown key name '{name}'"))?;
        sink_tap.key_down(spec);
        sink_tap.key_up(spec);
        Ok(())
    });

    let sink_down = Arc::clone(&sink);
    engine.register_fn("down", move |name: &str| -> Result<(), Box<rhai::EvalAltResult>> {
        let spec = parse_key_name(name)
            .ok_or_else(|| format!("Unknown key name '{name}'"))?;
        sink_down.key_down(spec);
        Ok(())
    });

    let sink_up = Arc::clone(&sink);
    engine.register_fn("up", move |name: &str| -> Result<(), Box<rhai::EvalAltResult>> {
        let spec = parse_key_name(name)
            .ok_or_else(|| format!("Unknown key name '{name}'"))?;
        sink_up.key_up(spec);
        Ok(())
    });

    let sink_combo = Arc::clone(&sink);
    engine.register_fn("combo", move |combo_str: &str| -> Result<(), Box<rhai::EvalAltResult>> {
        let (mods, target) = parse_combo(combo_str)
            .ok_or_else(|| format!("Invalid key combo '{combo_str}'"))?;
        for &m in &mods {
            sink_combo.key_down(m);
        }
        sink_combo.key_down(target);
        sink_combo.key_up(target);
        for &m in mods.iter().rev() {
            sink_combo.key_up(m);
        }
        Ok(())
    });

    let sink_text = Arc::clone(&sink);
    engine.register_fn("type_text", move |text: &str| {
        let clipped: String = text.chars().take(MAX_TEXT_LEN).collect();
        if !clipped.is_empty() {
            sink_text.type_text(&clipped);
        }
    });

    let sink_sleep = Arc::clone(&sink);
    let cancel_sleep = Arc::clone(&cancel);
    engine.register_fn("sleep_ms", move |ms: i64| {
        if ms <= 0 {
            return;
        }
        let clamped = (ms as u64).min(MAX_SCRIPT_SLEEP_MS);
        let _ = sink_sleep.sleep(Duration::from_millis(clamped), &cancel_sleep);
    });

    let sink_sleep2 = Arc::clone(&sink);
    let cancel_sleep2 = Arc::clone(&cancel);
    engine.register_fn("sleep", move |ms: i64| {
        if ms <= 0 {
            return;
        }
        let clamped = (ms as u64).min(MAX_SCRIPT_SLEEP_MS);
        let _ = sink_sleep2.sleep(Duration::from_millis(clamped), &cancel_sleep2);
    });

    let parse_btn = |raw: &str| -> Result<MouseButton, Box<rhai::EvalAltResult>> {
        MouseButton::parse(raw)
            .ok_or_else(|| format!("Unknown mouse button '{raw}'").into())
    };

    let sink_click = Arc::clone(&sink);
    engine.register_fn("click", move |btn: &str| -> Result<(), Box<rhai::EvalAltResult>> {
        let button = parse_btn(btn)?;
        sink_click.mouse_op(MouseOp::Button { button, down: true });
        sink_click.mouse_op(MouseOp::Button { button, down: false });
        Ok(())
    });

    let sink_dbl = Arc::clone(&sink);
    engine.register_fn("double_click", move |btn: &str| -> Result<(), Box<rhai::EvalAltResult>> {
        let button = parse_btn(btn)?;
        for _ in 0..2 {
            sink_dbl.mouse_op(MouseOp::Button { button, down: true });
            sink_dbl.mouse_op(MouseOp::Button { button, down: false });
        }
        Ok(())
    });

    let sink_mdown = Arc::clone(&sink);
    engine.register_fn("mouse_down", move |btn: &str| -> Result<(), Box<rhai::EvalAltResult>> {
        let button = parse_btn(btn)?;
        sink_mdown.mouse_op(MouseOp::Button { button, down: true });
        Ok(())
    });

    let sink_mup = Arc::clone(&sink);
    engine.register_fn("mouse_up", move |btn: &str| -> Result<(), Box<rhai::EvalAltResult>> {
        let button = parse_btn(btn)?;
        sink_mup.mouse_op(MouseOp::Button { button, down: false });
        Ok(())
    });

    let sink_scroll = Arc::clone(&sink);
    engine.register_fn("scroll", move |notches: i64| {
        let clamped = notches.clamp(-i64::from(MAX_WHEEL_NOTCHES), i64::from(MAX_WHEEL_NOTCHES)) as i32;
        if clamped != 0 {
            sink_scroll.mouse_op(MouseOp::Wheel {
                delta: clamped * WHEEL_DELTA,
                horizontal: false,
            });
        }
    });

    let sink_hscroll = Arc::clone(&sink);
    engine.register_fn("hscroll", move |notches: i64| {
        let clamped = notches.clamp(-i64::from(MAX_WHEEL_NOTCHES), i64::from(MAX_WHEEL_NOTCHES)) as i32;
        if clamped != 0 {
            sink_hscroll.mouse_op(MouseOp::Wheel {
                delta: clamped * WHEEL_DELTA,
                horizontal: true,
            });
        }
    });

    let sink_move = Arc::clone(&sink);
    engine.register_fn("mouse_move", move |dx: i64, dy: i64| {
        let cx = dx.clamp(-i64::from(MAX_MOUSE_MOVE), i64::from(MAX_MOUSE_MOVE)) as i32;
        let cy = dy.clamp(-i64::from(MAX_MOUSE_MOVE), i64::from(MAX_MOUSE_MOVE)) as i32;
        if cx != 0 || cy != 0 {
            sink_move.mouse_op(MouseOp::Move { dx: cx, dy: cy });
        }
    });
}

/// Interruptible sleep helper used by the production Win32 action sink.
pub fn interruptible_sleep(duration: Duration, cancel: &AtomicBool) -> bool {
    let start = Instant::now();
    while start.elapsed() < duration {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let remaining = duration.saturating_sub(start.elapsed());
        thread::sleep(remaining.min(Duration::from_millis(15)));
    }
    !cancel.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_run_records_actions_and_logs() {
        let res = dry_run_script(
            r#"
            if active_app() == "code.exe" {
                combo("Ctrl+Shift+P");
                sleep_ms(25);
                type_text("hi");
                log("ok:" + active_device());
            }
            "#,
            "code.exe",
            "1A2C:4FE8",
        );
        assert!(res.ok, "unexpected error: {:?}", res.error);
        assert_eq!(res.logs, vec!["ok:1A2C:4FE8"]);
        assert_eq!(
            res.actions,
            vec![
                "down:VK_A2",
                "down:VK_A0",
                "down:VK_50",
                "up:VK_50",
                "up:VK_A0",
                "up:VK_A2",
                "sleep:25ms",
                "text:hi",
            ]
        );
    }

    #[test]
    fn sandbox_stops_infinite_loop_via_ops_limit() {
        let sink = Arc::new(DryRunSink::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let res = run_script(
            "loop { let x = 1 + 1; }",
            "",
            "",
            ScriptLimits {
                max_operations: 500,
                max_duration: Duration::from_secs(2),
            },
            sink,
            cancel,
        );
        assert!(!res.ok);
        assert!(res.error.is_some());
    }

    #[test]
    fn sandbox_stops_when_timeout_expires() {
        let sink = Arc::new(DryRunSink::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let res = run_script(
            "let i = 0; while i < 1000000 { i += 1; }",
            "",
            "",
            ScriptLimits {
                max_operations: 50_000_000,
                max_duration: Duration::from_millis(10),
            },
            sink,
            cancel,
        );
        assert!(!res.ok);
    }

    #[test]
    fn sandbox_blocks_eval_and_syntax_errors() {
        let res = dry_run_script(r#"eval("1 + 1");"#, "", "");
        assert!(!res.ok);
        assert!(compile_script("let x = ;").is_err());
    }

    #[test]
    fn macro_timing_and_cancellation_work() {
        let sink = DryRunSink::default();
        let cancel = AtomicBool::new(false);
        let steps = vec![
            MacroStep::KeyTap {
                vk: b'A' as u16,
                scan_code: None,
                extended: false,
                label: "A".into(),
            },
            MacroStep::Delay { ms: 9_999 }, // clamped to MAX_MACRO_STEP_DELAY_MS (5000)
            MacroStep::Text {
                text: "done".into(),
            },
        ];
        execute_macro(&steps, &sink, &cancel).unwrap();
        assert_eq!(*sink.total_sleep_ms.lock().unwrap(), MAX_MACRO_STEP_DELAY_MS);
        assert_eq!(
            *sink.actions.lock().unwrap(),
            vec!["down:VK_41", "up:VK_41", "sleep:5000ms", "text:done"]
        );

        // Cancelled macro stops immediately before executing remaining steps.
        let sink2 = DryRunSink::default();
        let cancel2 = AtomicBool::new(true);
        execute_macro(&steps, &sink2, &cancel2).unwrap();
        assert!(sink2.actions.lock().unwrap().is_empty());
    }

    #[test]
    fn mouse_steps_repeat_mode_and_rhai_mouse_api_work() {
        let sink = DryRunSink::default();
        let cancel = AtomicBool::new(false);
        let steps = vec![
            MacroStep::MouseClick { button: MouseButton::X2 },
            MacroStep::MouseDoubleClick { button: MouseButton::Left },
            MacroStep::Wheel { notches: -2, horizontal: false },
            MacroStep::MouseMove { dx: 12, dy: -6 },
        ];
        execute_macro_with_mode(&steps, MacroPlayMode::Repeat, 2, Duration::ZERO, &sink, &cancel).unwrap();
        assert_eq!(sink.actions.lock().unwrap().len(), 16);

        let res = dry_run_script(
            r#"
            click("x2");
            double_click("left");
            mouse_down("right");
            mouse_up("right");
            scroll(-2);
            hscroll(1);
            mouse_move(5, -5);
            sleep(15);
            "#,
            "",
            "",
        );
        assert!(res.ok, "unexpected error: {:?}", res.error);
        assert_eq!(
            res.actions,
            vec![
                "mouse:down:X2",
                "mouse:up:X2",
                "mouse:down:Left",
                "mouse:up:Left",
                "mouse:down:Left",
                "mouse:up:Left",
                "mouse:down:Right",
                "mouse:up:Right",
                "mouse:wheel:V:-240",
                "mouse:wheel:H:120",
                "mouse:move:5,-5",
                "sleep:15ms",
            ]
        );
    }
}
