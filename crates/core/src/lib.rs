//! Focal's platform-neutral core: the state machine, rules engine, render
//! planner, settings and commands. Nothing in here touches an OS API; the
//! platform adapters feed it events and draw what it plans. See
//! docs/08-architecture.md and docs/adr/ADR-001.

pub mod color;
pub mod command;
pub mod controller;
pub mod corner;
pub mod desktop;
pub mod engine;
pub mod fade;
pub mod focus;
pub mod geometry;
pub mod hidden;
pub mod hotkey;
pub mod lock;
pub mod onlooker;
pub mod looks;
pub mod phone;
pub mod plan;
pub mod platform;
pub mod presenter;
pub mod remote;
pub mod settings;
pub mod shake;
pub mod status;
pub mod strip;
pub mod texture;
pub mod updates;

pub use command::{Command, Source, Suspension};
pub use engine::{Action, Engine, Status};
pub use fade::{Fader, SlotView, Target};
pub use geometry::{App, Display, DisplayId, Rect, Snapshot, Window, WindowId, space_sliding};
pub use plan::{Bypass, EffectParams, GradientParams, OverlayPlan, Plan};
pub use settings::{Resolved, Settings, SettingsFile};
