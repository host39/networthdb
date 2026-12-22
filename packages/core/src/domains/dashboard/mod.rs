//! Cashflow, spending and net worth over a range of days.

mod report;
pub mod repositories;
pub mod services;

pub use crate::domains::dashboard::report::{
    AccountAmount, Bucket, Cashflow, Dashboard, NamedAmount, NetWorth, SeriesPoint, TypeAmount,
};
