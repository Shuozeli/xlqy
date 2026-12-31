//! Browser text agent: a transparent `<input>` that owns keyboard focus while
//! an egui text field is focused, so the browser IME can compose into it.
//!
//! Composition, insertion and paste events are queued in JavaScript and
//! drained into the primary egui context every frame. Ordinary key presses are
//! re-dispatched to the canvas so winit, Bevy and egui keep receiving the same
//! `KeyboardEvent`s as without the agent (Enter, Tab, Backspace, hotkeys).

use super::AgentMessage;
use bevy::prelude::*;
use bevy_egui::{
    EguiInput, EguiInputSet, EguiOutput, EguiPostUpdateSet, EguiPreUpdateSet, EguiZoomFactor,
    PrimaryEguiContext,
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
let agent = null;
let canvas = null;
let queue = [];
// bevy_egui's own input, which it focuses on phones when a finger is lifted.
const EGUI_AGENT = 'egui_text_agent';
let focusCanvas = () => {};
let touched = false;
const IDLE_FRAMES = 5;
let idle = 0;
function typing() {
  const active = document.activeElement;
  return active !== null && (active === agent || active.id === EGUI_AGENT);
}
const FORWARDED = ['key', 'code', 'location', 'repeat', 'ctrlKey', 'shiftKey', 'altKey', 'metaKey'];
function forward(event) {
  if (!canvas) return;
  const init = { bubbles: true, cancelable: true };
  for (const name of FORWARDED) init[name] = event[name];
  canvas.dispatchEvent(new KeyboardEvent(event.type, init));
}
function composing(event) {
  return event.isComposing || event.keyCode === 229;
}
const MAC = navigator.userAgent.toLowerCase().includes('mac');
// Modifiers held according to their own keydown/keyup on the agent. A key
// event's flags normally agree; synthetic input (CDP Input.dispatchKeyEvent
// without `modifiers`) sends Meta/Control down, then a letter whose
// metaKey/ctrlKey are false.
const held = { Control: false, Meta: false, Shift: false, Alt: false };
function track(event, down) {
  if (event.key in held) held[event.key] = down;
}
// Ctrl/Cmd + letter (AltGr, which sets Ctrl+Alt, still types): queued with
// the modifier flags of this very event, never forwarded as a bare letter.
function shortcut(event) {
  const ctrl = event.ctrlKey || held.Control;
  const meta = event.metaKey || held.Meta;
  const alt = event.altKey || held.Alt;
  const shift = event.shiftKey || held.Shift;
  if (!(ctrl || meta) || alt) return null;
  if (!/^[a-zA-Z]$/.test(event.key)) return null;
  const flags = [ctrl, meta, shift, alt, MAC].map((flag) => (flag ? '1' : '0')).join('');
  return `${flags}:${event.key}`;
}
export function xlqy_ime_install(selector) {
  if (agent) return true;
  canvas = document.querySelector(selector);
  if (!canvas) return false;
  agent = document.createElement('input');
  agent.type = 'text';
  agent.id = 'xlqy-ime-agent';
  agent.tabIndex = -1;
  agent.spellcheck = false;
  for (const [name, value] of [['autocomplete', 'off'], ['autocorrect', 'off'],
      ['autocapitalize', 'off'], ['aria-hidden', 'true']]) {
    agent.setAttribute(name, value);
  }
  Object.assign(agent.style, {
    position: 'fixed', left: '0px', top: '0px', width: '1px', height: '1px',
    margin: '0', padding: '0', border: '0', outline: 'none',
    background: 'transparent', color: 'transparent', caretColor: 'transparent',
    opacity: '0', pointerEvents: 'none', zIndex: '0',
  });
  agent.addEventListener('compositionstart', () => { agent.value = ''; });
  agent.addEventListener('compositionupdate', (event) => {
    queue.push(['preedit', event.data || '']);
  });
  agent.addEventListener('compositionend', (event) => {
    queue.push(['commit', event.data || '']);
    agent.value = '';
  });
  agent.addEventListener('input', (event) => {
    if (event.isComposing || event.inputType === 'insertCompositionText') return;
    const text = agent.value;
    agent.value = '';
    if (text) queue.push(['text', text]);
  });
  agent.addEventListener('paste', (event) => {
    event.preventDefault();
    const text = event.clipboardData ? event.clipboardData.getData('text/plain') : '';
    if (text) queue.push(['paste', text]);
  });
  agent.addEventListener('blur', () => {
    for (const name of Object.keys(held)) held[name] = false;
  });
  agent.addEventListener('keydown', (event) => {
    track(event, true);
    if (composing(event)) return;
    // The paste shortcut keeps its default action (the `paste` event carries
    // the text) and is not forwarded, so its letter is never typed as well.
    // Everything else reaches the game through the canvas only.
    const paste = (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'v';
    if (paste) return;
    const chord = shortcut(event);
    if (chord) {
      queue.push(['shortcut', chord]);
      event.preventDefault();
      return;
    }
    forward(event);
    event.preventDefault();
  });
  agent.addEventListener('keyup', (event) => {
    const chord = shortcut(event);
    track(event, false);
    if (composing(event)) return;
    if (chord) {
      event.preventDefault();
      return;
    }
    forward(event);
    event.preventDefault();
  });
  document.body.appendChild(agent);
  // winit focuses the canvas on every press. With the phone's keyboard open
  // that closes the keyboard under the finger, the page moves, and a tap that
  // fits into one slow frame ends on another field than it began on: egui
  // sees no click and the next letters are lost. So a finger leaves the focus
  // where the text goes; `xlqy_ime_update` moves it once egui closes the field.
  window.addEventListener('pointerdown', (event) => {
    touched = event.pointerType === 'touch';
  }, true);
  focusCanvas = HTMLElement.prototype.focus.bind(canvas);
  canvas.focus = (options) => {
    if (!(touched && typing())) focusCanvas(options);
  };
  return true;
}
export function xlqy_ime_update(open, x, y, width, height) {
  if (!agent) return false;
  if (open || !typing()) idle = 0;
  if (open) {
    const bounds = canvas.getBoundingClientRect();
    agent.style.left = `${bounds.left + x}px`;
    agent.style.top = `${bounds.top + y}px`;
    agent.style.width = `${Math.max(1, width)}px`;
    agent.style.height = `${Math.max(1, height)}px`;
    agent.style.fontSize = `${Math.max(1, height)}px`;
    if (document.activeElement !== agent) agent.focus({ preventScroll: true });
  } else if (typing()) {
    // On an iPhone bevy_egui's input takes the focus a moment before egui
    // opens the field, and only a finger may open the keyboard there: give
    // the field a few frames before the keyboard is closed again.
    idle += 1;
    if (document.activeElement === agent || idle > IDLE_FRAMES) {
      agent.value = '';
      document.activeElement.blur();
      focusCanvas({ preventScroll: true });
    }
  }
  return document.activeElement === agent;
}
export function xlqy_ime_focused() {
  return agent !== null && document.activeElement === agent;
}
export function xlqy_ime_drain() {
  const drained = queue;
  queue = [];
  return drained;
}
"#)]
extern "C" {
    fn xlqy_ime_install(selector: &str) -> bool;
    fn xlqy_ime_update(open: bool, x: f32, y: f32, width: f32, height: f32) -> bool;
    fn xlqy_ime_focused() -> bool;
    fn xlqy_ime_drain() -> js_sys::Array;
}

pub(super) fn build(app: &mut App) {
    app.add_systems(Startup, install)
        .add_systems(
            PreUpdate,
            feed_agent_events
                .after(EguiInputSet::WriteEguiEvents)
                .in_set(EguiPreUpdateSet::ProcessInput),
        )
        .add_systems(
            PostUpdate,
            place_agent.after(EguiPostUpdateSet::ProcessOutput),
        );
}

fn install() {
    if !xlqy_ime_install("#game") {
        warn!("IME text agent not installed: canvas #game is missing");
    }
}

fn feed_agent_events(mut contexts: Query<&mut EguiInput, With<PrimaryEguiContext>>) {
    let Ok(mut input) = contexts.single_mut() else {
        return;
    };
    // The agent owns DOM focus while a field is edited; the canvas (and so
    // the Bevy window) reports unfocused, but the game page is still active.
    if xlqy_ime_focused() {
        input.focused = true;
    }
    for entry in xlqy_ime_drain().iter() {
        let pair = js_sys::Array::from(&entry);
        let (Some(kind), Some(text)) = (pair.get(0).as_string(), pair.get(1).as_string()) else {
            continue;
        };
        if let Some(message) = AgentMessage::decode(&kind, text) {
            input.events.extend(message.into_egui_events());
        }
    }
}

fn place_agent(contexts: Query<(&EguiOutput, &EguiZoomFactor), With<PrimaryEguiContext>>) {
    let Ok((output, zoom)) = contexts.single() else {
        return;
    };
    match super::agent_rect(output.platform_output.ime.as_ref(), zoom.zoom_factor) {
        Some([x, y, width, height]) => xlqy_ime_update(true, x, y, width, height),
        None => xlqy_ime_update(false, 0.0, 0.0, 0.0, 0.0),
    };
}
