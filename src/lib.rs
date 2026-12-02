#![doc = include_str!("../README.md")]
#![warn(missing_docs)]

mod client;
mod error;
mod extract;
mod routes;
mod types;

pub use client::{BASE_URL, Builder, Datacircle};
pub use error::Error;
pub use reqwest::{StatusCode, Url};
pub use routes::{configure, scope};
pub use types::{Api, BestPlans, Plan, PlanSearch, Provider, ProviderApi, ProviderPlans, Search, Sort, TopPlan};
