//! Layered (Sugiyama) graph layout, within-layer ordering, edge routing, connectors,
//! shared layered scene rendering and monotonic streaming stability.

mod along;
mod channel;
pub(crate) mod connector;
pub(crate) mod draw;
pub(crate) mod layered;
mod order;
mod rank;
pub(crate) mod route;
mod simplex;
pub(crate) mod steady;
