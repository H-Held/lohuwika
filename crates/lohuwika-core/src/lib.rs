// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! lohuwika-core: port of the C++ simulation core (`engine/`, see docs/RUST_MIGRATION.md).
//!
//! Modules follow the C++ headers: [`version`] (`core/version.hpp`), [`firmware`]
//! (`firmware/pin_bridge.hpp`), [`dual`] (`sim/dual.hpp`) and the solver and circuit modules.

pub mod comm;
pub mod dual;
pub mod emi;
pub mod error;
pub mod expr;
pub mod ext;
pub mod firmware;
pub mod magnetics;
pub mod noise;
pub mod pattern;
pub mod period_cache;
pub mod power_monitor;
pub mod sim;
pub mod version;

pub use error::{Error, Result};
