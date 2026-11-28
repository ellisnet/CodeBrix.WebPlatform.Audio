//! The few pieces of page every page uses (Tailwind classes only: the site's policy allows no inline styles).

use dioxus::prelude::*;

/// A page's title and what it shows.
#[component]
pub fn PageHead(title: String, children: Element) -> Element {
    rsx! {
        h1 { class: "text-2xl font-semibold", "{title}" }
        div { class: "mt-2 max-w-3xl text-sm text-slate-700", {children} }
    }
}

/// A titled group of controls and read-outs.
#[component]
pub fn Panel(title: String, children: Element) -> Element {
    rsx! {
        section { class: "mt-6 rounded-lg border border-slate-200 p-4",
            h2 { class: "text-lg font-semibold", "{title}" }
            div { class: "mt-3 space-y-2", {children} }
        }
    }
}

/// The class of a button.
pub const BUTTON: &str = "rounded bg-indigo-600 px-3 py-1 text-sm text-white hover:bg-indigo-500 disabled:bg-slate-400";

/// The class of a quieter button.
pub const BUTTON_QUIET: &str = "rounded border border-slate-300 px-3 py-1 text-sm text-slate-800 hover:bg-slate-100";

/// The class of a line of numbers.
pub const READOUT: &str = "font-mono text-xs text-slate-700";

/// A row of controls.
#[component]
pub fn Row(children: Element) -> Element {
    rsx! { div { class: "flex flex-wrap items-center gap-2", {children} } }
}

/// A line of text that says what happened (errors in red).
#[component]
pub fn Note(text: String) -> Element {
    let class = if text.starts_with("Error") || text.contains("failed") { "font-mono text-xs text-red-700" } else { READOUT };
    rsx! { p { class: "{class}", "{text}" } }
}

/// A bar of `value` (0..1) drawn with the HTML meter element (no canvas, no style attribute).
#[component]
pub fn Bar(value: f64, label: String) -> Element {
    let value = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
    rsx! {
        div { class: "flex items-center gap-2 font-mono text-xs",
            span { class: "w-28 shrink-0 text-slate-600", "{label}" }
            meter { class: "h-3 w-64", min: "0", max: "1", value: "{value:.4}" }
            span { class: "w-14 text-right", "{value:.3}" }
        }
    }
}
