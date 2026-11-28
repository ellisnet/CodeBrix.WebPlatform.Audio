//! A frame loop of the engine's own, for an application that has none.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;

use super::engine::AudioEngine;
use super::js;

type FrameCallback = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

/// The engine's own animation-frame loop ([`AudioEngine::run_frame_loop`]): it calls
/// [`AudioEngine::update`] every frame until this handle is dropped.
pub struct FrameLoop {
    callback: FrameCallback,
    handle: Rc<Cell<i32>>,
}

impl FrameLoop {
    pub(super) fn start(engine: AudioEngine) -> FrameLoop {
        let callback: FrameCallback = Rc::new(RefCell::new(None));
        let handle = Rc::new(Cell::new(0));
        let again = callback.clone();
        let next_handle = handle.clone();
        *callback.borrow_mut() = Some(Closure::<dyn FnMut(f64)>::new(move |timestamp: f64| {
            if engine.inner.try_borrow_mut().is_ok() {
                engine.update(timestamp);
            }
            if let (Some(window), Some(closure)) = (js::window(), again.borrow().as_ref()) {
                if let Ok(id) = window.request_animation_frame(closure.as_ref().unchecked_ref()) {
                    next_handle.set(id);
                }
            }
        }));
        if let (Some(window), Some(closure)) = (js::window(), callback.borrow().as_ref()) {
            if let Ok(id) = window.request_animation_frame(closure.as_ref().unchecked_ref()) {
                handle.set(id);
            }
        }
        FrameLoop { callback, handle }
    }
}

impl Drop for FrameLoop {
    fn drop(&mut self) {
        if let Some(window) = js::window() {
            let _ = window.cancel_animation_frame(self.handle.get());
        }
        // Breaks the loop's reference to itself; the closure is let go with it.
        self.callback.borrow_mut().take();
    }
}
