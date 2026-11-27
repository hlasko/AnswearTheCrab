#![recursion_limit = "512"]

pub mod aeo;
pub mod app;
pub mod domain;
pub mod landing;
pub mod markdown;
#[cfg(feature = "ssr")]
pub mod connectors;
pub mod prompt_discovery;
pub mod radar;

#[cfg(feature = "ssr")]
pub mod ai_answers;
#[cfg(feature = "ssr")]
pub mod api;
#[cfg(feature = "ssr")]
pub mod auth;
#[cfg(feature = "ssr")]
pub mod brief_job;
#[cfg(feature = "ssr")]
pub mod draft_job;
#[cfg(feature = "ssr")]
pub mod jobs;
#[cfg(feature = "ssr")]
pub mod pages;
#[cfg(feature = "ssr")]
pub mod projects;
#[cfg(feature = "ssr")]
pub mod providers;
#[cfg(feature = "ssr")]
pub mod research;
#[cfg(feature = "ssr")]
pub mod summarise;
#[cfg(feature = "ssr")]
pub mod watch;
#[cfg(feature = "ssr")]
pub mod writer;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    use crate::app::*;
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(App);
}
