// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Test program: library parts and stimulus. One module per file of `tests/`.

#[path = "../../../lohuwika-cosim/tests/support/fake.rs"]
mod fake;
#[path = "../support/part_file.rs"]
mod part_file;
#[path = "../support/mod.rs"]
mod support;

#[path = "../board_capacitance.rs"]
mod board_capacitance;
#[path = "../board_coupling.rs"]
mod board_coupling;
#[path = "../board_parasitics.rs"]
mod board_parasitics;
#[path = "../fuse.rs"]
mod fuse;
#[path = "../inductor_docs.rs"]
mod inductor_docs;
#[path = "../inductor_tables.rs"]
mod inductor_tables;
#[path = "../library_data.rs"]
mod library_data;
#[path = "../library_parts.rs"]
mod library_parts;
#[path = "../loads.rs"]
mod loads;
#[path = "../nested_part_short.rs"]
mod nested_part_short;
#[path = "../nested_part_values.rs"]
mod nested_part_values;
#[path = "../nested_part_words.rs"]
mod nested_part_words;
#[path = "../noise_sources.rs"]
mod noise_sources;
#[path = "../part_limits.rs"]
mod part_limits;
#[path = "../pcb_coils.rs"]
mod pcb_coils;
#[path = "../prima.rs"]
mod prima;
#[path = "../stimulus.rs"]
mod stimulus;
#[path = "../stimulus_codes.rs"]
mod stimulus_codes;
#[path = "../stimulus_profiles.rs"]
mod stimulus_profiles;
