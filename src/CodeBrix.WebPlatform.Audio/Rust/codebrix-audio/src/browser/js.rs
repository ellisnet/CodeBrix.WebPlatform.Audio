//! Small helpers on the browser objects (Rust only, through web-sys and js-sys).
//!
//! OUTSIDE A BROWSER (the machine that draws an application's pages ahead of time, a unit test)
//! every call of web-sys and js-sys panics, so what this module and [`super::graph`] ask of the
//! browser is answered there without it: no window, a clock at 0, an audio context that never
//! runs, nodes that are nothing ([`nothing`]). Everything above them is the same code on both
//! machines.

use js_sys::{Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{AudioContext, Window};

use crate::error::AudioError;

/// True in a browser; false in a program of the machine's own, where there is no browser to call.
pub(crate) const IN_A_BROWSER: bool = cfg!(target_arch = "wasm32");

/// What stands for a browser object outside a browser: the value `undefined`, which can be held,
/// cloned and dropped there. Calling anything on it panics.
pub(crate) fn nothing<T: JsCast>() -> T {
    JsValue::UNDEFINED.unchecked_into()
}

/// The window; None outside a page (a worker) and outside a browser.
pub(crate) fn window() -> Option<Window> {
    if !IN_A_BROWSER {
        return None;
    }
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
    if !IN_A_BROWSER {
        return 0.0;
    }
    let target: &JsValue = context.as_ref();
    let output = number_property(target, "outputLatency").unwrap_or(0.0).max(0.0);
    let base = number_property(target, "baseLatency").unwrap_or(0.0).max(0.0);
    output + base
}

/// The context's state as text ("running", "suspended", "closed", or "interrupted" in browsers
/// that report it), read by reflection so that a state the bindings do not list is seen as it is.
/// Outside a browser "suspended", as in a browser before the visitor's first action.
pub(crate) fn context_state(context: &AudioContext) -> String {
    if !IN_A_BROWSER {
        return "suspended".to_string();
    }
    let target: &JsValue = context.as_ref();
    Reflect::get(target, &JsValue::from_str("state")).ok().and_then(|v| v.as_string()).unwrap_or_default()
}
