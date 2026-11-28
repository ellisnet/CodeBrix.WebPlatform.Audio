//! Small helpers on the browser objects (Rust only, through web-sys and js-sys).

use js_sys::{Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{AudioContext, Window};

use crate::error::AudioError;

/// The window; None outside a page (a worker).
pub(crate) fn window() -> Option<Window> {
    web_sys::window()
}

/// performance.now() in milliseconds (0 when there is no window).
pub(crate) fn performance_now() -> f64 {
    window().and_then(|w| w.performance()).map_or(0.0, |p| p.now())
}

/// A JavaScript error value as plain text.
pub(crate) fn describe(value: &JsValue) -> String {
    if let Some(error) = value.dyn_ref::<js_sys::Error>() {
        return String::from(error.message());
    }
    value.as_string().unwrap_or_else(|| format!("{value:?}"))
}

/// A browser refusal as an [`AudioError`].
pub(crate) fn browser_error(value: JsValue) -> AudioError {
    AudioError::Browser(describe(&value))
}

/// Waits for a promise.
pub(crate) async fn wait(promise: Promise) -> Result<JsValue, JsValue> {
    JsFuture::from(promise).await
}

/// Lets the browser run (other tasks, a frame) before going on: a timer of 0 ms.
pub(crate) async fn yield_now() {
    let promise = Promise::new(&mut |resolve, _reject| {
        if let Some(w) = window() {
            if w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 0).is_ok() {
                return;
            }
        }
        let _ = resolve.call0(&JsValue::NULL);
    });
    let _ = JsFuture::from(promise).await;
}

/// Waits `milliseconds` (a timer).
pub(crate) async fn sleep_ms(milliseconds: i32) {
    let promise = Promise::new(&mut |resolve, _reject| {
        if let Some(w) = window() {
            if w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, milliseconds).is_ok() {
                return;
            }
        }
        let _ = resolve.call0(&JsValue::NULL);
    });
    let _ = JsFuture::from(promise).await;
}

/// A number property the bindings do not cover (`outputLatency`, `baseLatency`), read by
/// reflection; None where the browser has no such property or it is not a finite number.
pub(crate) fn number_property(target: &JsValue, name: &str) -> Option<f64> {
    let value = Reflect::get(target, &JsValue::from_str(name)).ok()?;
    value.as_f64().filter(|v| v.is_finite())
}

/// The output delay the browser reports for an audio context: `outputLatency` plus `baseLatency`
/// (each 0 where absent), in seconds.
pub(crate) fn reported_output_delay(context: &AudioContext) -> f64 {
    let target: &JsValue = context.as_ref();
    let output = number_property(target, "outputLatency").unwrap_or(0.0).max(0.0);
    let base = number_property(target, "baseLatency").unwrap_or(0.0).max(0.0);
    output + base
}

/// The context's state as text ("running", "suspended", "closed", or "interrupted" in browsers
/// that report it), read by reflection so that a state the bindings do not list is seen as it is.
pub(crate) fn context_state(context: &AudioContext) -> String {
    let target: &JsValue = context.as_ref();
    Reflect::get(target, &JsValue::from_str("state")).ok().and_then(|v| v.as_string()).unwrap_or_default()
}
