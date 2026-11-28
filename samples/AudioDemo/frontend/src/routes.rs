//! The pages, inside the one layout (`SiteLayout`), in the order of the navigation.

use dioxus::prelude::*;

use crate::layout::SiteLayout;
use crate::pages::analysis::Analysis;
use crate::pages::effects::Effects;
use crate::pages::formats::Formats;
use crate::pages::home::Home;
use crate::pages::loops::Loops;
use crate::pages::mixing::Mixing;
use crate::pages::positional::Positional;
use crate::pages::raw::RawSamples;
use crate::pages::streaming::Streaming;
use crate::pages::timeline::TimelinePanel;
use crate::pages::timing::Timing;
use crate::selftest::SelfTest;

/// The pages.
#[derive(Clone, Debug, PartialEq, Routable)]
#[rustfmt::skip]
pub enum Route {
    #[layout(SiteLayout)]
        #[route("/")]
        Home {},
        #[route("/timing")]
        Timing {},
        #[route("/formats")]
        Formats {},
        #[route("/streaming")]
        Streaming {},
        #[route("/loops")]
        Loops {},
        #[route("/mixing")]
        Mixing {},
        #[route("/positional")]
        Positional {},
        #[route("/effects")]
        Effects {},
        #[route("/raw")]
        RawSamples {},
        #[route("/analysis")]
        Analysis {},
        #[route("/timeline")]
        TimelinePanel {},
        #[route("/self-test")]
        SelfTest {},
}
