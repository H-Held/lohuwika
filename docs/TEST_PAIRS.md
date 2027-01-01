# Test pairs

Every public feature, command, option and diagnostic code with a positive and a negative test
(LoHuWiKa#003, rule: [WORKFLOW.md](WORKFLOW.md#always-positive-and-negative)).

- **Test name:** `<crate>/<file>::<function>` without `lohuwika-`: `cli/op::c1_divider` is `c1_divider`
  in `crates/lohuwika-cli/tests/op.rs` or, if there is none, in `crates/lohuwika-cli/src/op.rs`.
  `library/valid/<name>` and `library/invalid/<name>` are the fixtures in `library/tests/`, run by
  `crates/lohuwika-libcheck/tests/fixtures.rs`.
- **Positive:** valid input that comes close to the rule of the row and passes. **Negative:** the
  error with its exact text, a limit, or a wrong result that is found.
- **Check:** `crates/lohuwika-cli/tests/test_pairs.rs`, part of every test run. It fails on a missing
  test, an unknown test name, and on a command, option or code without a row.
- **New feature or code:** add its row in the same ticket.

## Commands

| Feature | Positive | Negative |
|---|---|---|
| `lohuwika run` | `cli/cli::rc_low_pass_matches_the_analytic_step_response` | `cli/cli::usage_errors_and_help` |
| `lohuwika convert` | `cli/stream_output::converted_binary_file_equals_the_csv_of_the_run` | `cli/stream_output::damaged_table_keeps_the_old_csv` |
| `lohuwika import asc` | `cli/import_asc::c1_c6_c7_c13_rc_low_pass_runs` | `cli/import_asc::wrong_command_lines` |
| `lohuwika import kicad` | `cli/import_kicad::c1_r8_example_runs_like_the_hand_written_netlist` | `cli/import_kicad::wrong_command_lines` `cli/import_kicad::warnings_of_an_unfinished_schematic` |
| `lohuwika cache` | `cli/cache::size_limit_info_and_clear` | `cli/usage_errors::cache_command_knows_info_and_clear` |
| `lohuwika robust` | `cli/robust::c1_open_and_short_of_both_resistors_break_the_check` | `cli/robust::c5_netlist_without_check_is_e1310` |
| `lohuwika layout` | `cli/layout_cli::c1_info_json_through_the_binary` | `cli/layout_cli::layout_usage_errors` |
| `lohuwika layout info` | `layout/info::c1_counts_equal_the_hand_counts` | `layout/info::c11_missing_board_file` |
| `lohuwika layout dc` | `layout/dc::c1_strip_resistance_equals_rho_l_over_wt` `layout/dc_exact::a_bend_counts_0_559_squares_and_converges` | `layout/dc::c8_source_without_sink_is_e0900` |
| `lohuwika layout field` | `layout/field::c2_strip_arrows_point_from_source_to_sink` | `layout/field::c10_unknown_reference_net_is_e0940` |
| `lohuwika layout crossings` | `layout/crossings::c1_c2_crossing_sticks_are_counted_once` | `layout/crossings::config_errors_name_file_and_line` |
| `lohuwika layout kelvin` | `layout/kelvin::c1_c4_c6_c9_a_good_connection_has_no_finding` `layout/kelvin::a_cut_next_to_a_sharp_corner_does_not_move_the_tap` | `layout/kelvin::c2_a_tap_on_the_outer_edge_is_found` `layout/kelvin::random_cuts_do_not_change_the_answer` |
| `lohuwika layout loops` | `layout/loops::c13_way_along_the_copper_of_a_converter` | `layout/loops::c2_a_pad_without_tracks_is_found` |
| `lohuwika layout decoupling` | `layout/decoupling::c1_c3_c13_a_close_capacitor_is_good` | `layout/decoupling::c7_a_capacitor_on_other_nets_is_a_finding` |
| `lohuwika layout stray` | `layout/stray::c13_voltage_of_a_drum_equals_the_hand_value` | `layout/stray::c10_inductor_without_construction` |
| `lohuwika layout coil` | `cli/pcb_coils::c21_documented_commands_run` `layout/coil::c1_straight_track_has_the_values_of_the_formula` `layout/coil::c2_a_zone_like_a_track_has_its_values` `layout/coil::c4_square_spiral_is_near_the_wheeler_formula` `layout/coil::c6_two_layers_with_a_via` `layout/coil::an_arc_has_the_inductance_of_a_neumann_sum` `layout/coil::the_tool_hf_has_the_same_values_at_low_frequency` | `layout/coil::c16_too_many_pieces` `layout/coil::c5_the_direction_of_the_current_counts` |
| `layout coil`, copper of another net | `layout/coil::c4_square_spiral_is_near_the_wheeler_formula` | `layout/coil::c17_copper_of_another_net_is_a_warning` |
| `[[coil]]` of the layout config | `layout/coil::c3_use_tracks_ignores_zones` | `layout/coil::config_errors` |
| `[parasitics]` of the layout config | `layout/parasitics::c13_a_net_of_the_config_must_exist` | `cli/board_parasitics::c13_an_unknown_net_of_the_config` |
| `lohuwika layout hf` | `layout/hf::c5_c12_high_frequency_returns_under_the_trace` `layout/hf::c1_bar_self_inductance_equals_ruehli` | `layout/hf::c10_negative_frequency_is_e0951` `layout/hf::c7_too_fine_grid_stops_before_the_matrix` |
| `lohuwika layout thermal` | `layout/thermal::c1_fin_matches_the_formula` `layout/thermal::a_board_cools_by_radiation_with_the_fourth_power_in_kelvin` | `layout/thermal::c2_without_convection_on_one_side_the_fin_check_fails` `layout/thermal::c10_with_half_the_copper_conductivity_the_fin_check_fails` |
| `lohuwika layout scenario` | `cli/layout_cli::scenario_writes_its_report` `layout/scenario::c8_small_board_writes_the_whole_report` `layout/scenario::c2_c5_c9_edge_cascade_starts_at_the_screw` | `cli/layout_cli::scenario_errors` `layout/scenario::wrong_scenario_files` `layout/scenario::physics_checks_find_a_wrong_log` |
| `layout stray`, return wire of a toroid (`winding_return_radius`) | `layout/stray::t290_return_outside_against_top_is_above_10` `layout/stray::t290_drum_against_toroid_is_near_80` `libcheck/winding_return::a_toroid_takes_the_radius_of_its_return_wire` | `libcheck/winding_return::a_wrong_radius_is_an_error` `layout/stray::t290_without_a_radius_nothing_changes` |
| `layout stray`, field of an air gap | `layout/stray::ctl307_c01_gap_field_of_the_coupled_inductor` `layout/stray::every_library_part_with_a_gap_has_its_data` | `layout/stray::ctl307_c02_gap_without_the_data_for_its_field` |
| `lohuwika report` | `cli/pdf_report::c1_report_of_an_example_is_a4_with_embedded_fonts_and_all_checks` | `cli/pdf_report::c7_project_without_results_gives_e1302` |
| `lohuwika test` | `cli/test_cmd::c3_runs_all_tests_in_file_order` | `cli/test_cmd::c9_invalid_tests` `cli/test_cmd::a_netlist_with_steps_is_an_error` |
| `lohuwika check-project` | `cli/project_sidecar::c19_check_of_the_clean_example_writes_nothing` `cli/project_sidecar::paths_with_a_space_in_the_messages` | `cli/project_sidecar::paths_with_a_space_in_the_messages` `cli/project_sidecar::c20_three_kinds_of_problem_at_once` `cli/project_sidecar::c21_check_with_a_wrong_command_line_or_a_missing_file` |
| `lohuwika run <project>` | `cli/project_sidecar::c1_a_device_on_nets_is_the_hand_written_card` | `cli/project_sidecar::c2_unknown_part_and_twice_the_same_name` |
| `lohuwika library-test` | `cli/library_parts::library_reference_tests` | `cli/library_parts::library_reference_tests_detects_wrong_value` |
| `lohuwika mech modal` | `layout/mech::c1_simply_supported_rectangle_matches_navier` | `cli/mech_cli::unknown_mech_tool_and_option_are_usage_errors` |
| `lohuwika route` | `cli/route_cli::route_writes_the_routed_board_and_exits_0` | `cli/route_cli::unrouted_net_exits_3` |
| `lohuwika calc trace-width` | `cli/calc_cli::c1_trace_width` | `cli/calc_cli::c8_c11_values_must_be_positive` |
| `lohuwika calc divider` | `cli/calc_cli::c2_divider_takes_the_best_pair_of_the_series` | `cli/calc_cli::c9_c10_voltages_in_the_wrong_order` |
| `lohuwika calc rc` | `cli/calc_cli::c3_rc_and_its_missing_part` | `cli/calc_cli::c7_missing_option` |
| `lohuwika calc led` | `cli/calc_cli::c4_led_takes_the_next_series_value_up` | `cli/calc_cli::c9_c10_voltages_in_the_wrong_order` |
| `lohuwika calc via` | `cli/calc_cli::c5_via` | `cli/calc_cli::c8_c11_values_must_be_positive` |
| `lohuwika calc wire` | `cli/calc_sizing::c1_wire_by_voltage_drop` | `cli/calc_sizing::c2_c3_drop_that_cannot_be_met` |
| `lohuwika calc awg` | `cli/calc_sizing::c4_awg_both_ways` | `cli/calc_sizing::c5_c7_c11_values_must_be_positive` |
| `lohuwika calc shunt` | `cli/calc_sizing::c6_shunt` | `cli/calc_sizing::c5_c7_c11_values_must_be_positive` |
| `lohuwika calc ripple` | `cli/calc_sizing::c8_ripple_and_inductance` | `cli/calc_sizing::c9_buck_only_lowers` |
| `lohuwika calc decap` | `cli/calc_sizing::c10_decoupling` | `cli/calc_sizing::c5_c7_c11_values_must_be_positive` |
| `lohuwika comm check` | `cli/comm::c1_rate_inside_the_limit` | `cli/comm::c2_rate_outside_of_the_limit` |
| `lohuwika emi` | `cli/emi::c2_c4_detectors_agree_on_a_sine` | `cli/emi::c6_c9_c10_errors` |
| `lohuwika fit` | `cli/fit::fit013_measurement_from_the_closed_solution` | `cli/fit::fit013_c22_poor_fit_is_reported` |
| `lohuwika fit rational` | `cli/fit::c1_c2_poles_of_a_known_function` | `cli/fit::c8_c9_wrong_data` |
| `lohuwika trace stats` | `trace/stats::c6_repeats_error_loops_and_top_10` | `cli/trace_cli::c11_stats_skips_corrupt_lines` |
| `lohuwika trace compare` | `cli/trace_cli::c7_compare_reports_and_exits_0` | `cli/trace_cli::c8_fail_above_exits_1_and_names_the_tool` |
| `lohuwika session` | `cli/session::step074_c01_hello_has_the_version` `cli/session::t381_a_pulse_goes_on_after_the_end_of_tran` | `cli/session::step074_arguments_are_refused` `cli/session::t381_a_wrong_stop_is_refused` `cli/session::t381_ids_are_not_used_again` |
| `lohuwika --version` | `cli/version::c3_plain_version_unchanged` | `cli/version::c4_other_arguments_after_version_are_usage_errors` |
| `lohuwika --help` | `cli/cli::usage_errors_and_help` | `cli/docs_commands::c5_options_exist_in_help` |
| `lohuwika-libcheck check` | `libcheck/cli::check_valid_file_has_no_diagnostics` | `libcheck/cli::check_missing_path_reports_e0002` |
| `lohuwika-libcheck explain` | `libcheck/cli::explain_known_code_prints_long_text` `libcheck/stimulus_codes::explain_knows_the_codes` | `libcheck/cli::explain_unknown_code_is_usage_error` |
| `lohuwika-libcheck codes` | `libcheck/cli::codes_json_lists_all_codes` | `libcheck/cli::codes_unknown_format_is_usage_error` |
| `lohuwika-libcheck list` | `libcheck/fuse::c1_every_family_is_listed_without_errors` `libcheck/fuse::list_as_json_has_the_ratings_and_errors_have_codes` | `libcheck/fuse::c12_a_missing_file_is_missing_in_the_list` `libcheck/fuse::list_as_json_has_the_ratings_and_errors_have_codes` |
| `lohuwika-libcheck check --datasheet-points` | `libcheck/fuse::c13_known_values_come_back` | `libcheck/fuse::c14_contradicting_points_are_refused` `libcheck/fuse::wrong_point_files_are_refused` |
| `[fuse]`: type of the parameters; `.stim` with a comma in a pad number | `libcheck/fuse::c1_every_family_is_listed_without_errors` `cli/fuse::t371_comma_in_a_pad_number` | `libcheck/fuse::wrong_tables_are_refused` `cli/fuse::t371_comma_in_a_pad_number` |
| `lohuwika-libcheck merge` | `libcheck/cli::merge_override_writes_library_and_report` `libcheck/cli::merge_keeps_a_part_from_outside_of_its_library_inside_of_the_output` `libcheck/library_data::c4_merge_copies_the_bytes` | `libcheck/ctest::merge_conflict_is_error` `libcheck/cli::merge_replaces_a_part_file_only_with_force` `libcheck/library_data::c3_merge_keeps_the_files_of_the_sources` |
| `lohuwika-libcheck selftest` | `libcheck/ctest::selftest_passes` | `libcheck/cli::unknown_command_suggests_a_command` |

## Options

| Option | Positive | Negative |
|---|---|---|
| `--trace` | `cli/trace_cli::c5_trace_option_records_a_run` | `cli/trace_cli::c10_unwritable_trace_warns_and_keeps_the_result` |
| `run --output` | `cli/stream_output::file_equals_standard_output_for_every_thread_count` | `cli/stream_output::failed_run_keeps_the_old_output_and_leaves_no_part_file` |
| `run --format` | `cli/compact_results::packed_file_converts_to_the_same_csv` | `cli/stream_output::wrong_convert_and_format_options_are_usage_errors` |
| `run --temp` | `cli/temperature::c1_line_and_option` | `cli/temperature::c2_below_absolute_zero` |
| `run --digits` | `cli/compact_results::fewer_digits_give_a_smaller_file_within_the_digits` | `cli/compact_results::bad_options_are_usage_errors` |
| `run --save` | `cli/compact_results::save_keeps_time_and_the_chosen_columns` | `cli/compact_results::unknown_saved_signals_are_errors` |
| `run --record` | `cli/record_none::c1_every_measurement_netlist_gives_the_same_bits` | `cli/record_none::options_that_need_the_rows_are_usage_errors` |
| `run --record checks` | `cli/record_checks::c1_only_time_and_the_measured_signals` | `cli/record_checks::c2_c9_checks_without_a_measurement_is_e1071` |
| `run --record on-fail`, `pre-post` | `cli/record_on_fail::c1_c7_only_rows_of_failed_runs` | `cli/record_on_fail::c4_c6_errors` |
| `pre-post`, net at ground | `cli/record_on_fail::t314_a_net_at_ground_is_0_in_every_mode` | `cli/record_on_fail::t314_the_net_with_its_feature_is_not_0` |
| Rows of library parts one by one | `cli/library_streams::t321_c1_streamed_rows_are_those_of_the_whole_run` `cli/library_streams::t321_long_runs_are_repeated_instead_of_kept` | `cli/library_streams::t321_c2_power_states_behave_as_before` |
| `--record checks`, net at ground | `cli/library_streams::t321_c3_checks_have_a_net_at_ground` | `cli/library_streams::t321_c3_checks_have_a_net_at_ground` |
| `run --window` | `cli/record_checks::c3_window_cuts_rows_not_measurements` | `cli/record_checks::c4_bad_windows_are_e1072` |
| `run --steady` | `cli/steady::steady018_c01_c08_buck_settles` | `cli/steady::steady018_c02_unknown_probe_is_e0320` |
| `run --steady-tol` | `cli/steady::steady018_c10_slow_drift_needs_a_strict_tolerance` | `cli/steady::steady018_c03_c04_bad_values_are_e0321` |
| `run --steady-abstol` | `cli/steady::a_large_absolute_tolerance_settles_earlier_more_cycles_later` | `cli/steady::steady018_c03_c04_bad_values_are_e0321` |
| `run --steady-cycles` | `cli/steady::a_large_absolute_tolerance_settles_earlier_more_cycles_later` | `cli/steady::steady018_c03_c04_bad_values_are_e0321` |
| `run --steady-stop` | `cli/steady::steady018_c12_c13_stop_when_settled` | `cli/steady::steady018_c05_options_that_do_not_fit` |
| `run --steady-extra-cycles` | `cli/steady::steady018_c12_c13_stop_when_settled` | `cli/steady::steady018_c05_options_that_do_not_fit` |
| `run --period-cache` | `cli/period_cache::cache031_c03_c08_c09_pwm_is_replayed` `cli/period_cache::cache031_c13_pwm_of_a_second` `cli/period_cache::cache031_c14_astable` `cli/period_cache::cache031_c14_astable_with_another_start` `cli/period_cache::cache031_c14_astable_with_other_values` `cli/period_cache::a_step_of_a_source_is_not_skipped` | `cli/period_cache::a_slow_drift_is_not_frozen` `cli/period_cache::circuits_without_the_cache` `cli/period_cache::options_that_do_not_fit` `cli/period_cache::a_repeated_pwl_has_no_period` `cli/period_cache::fixed_steps_and_shooting_have_no_cache` |
| `run --cache-q` | `cli/period_cache::cache031_c13_pwm_of_a_second` | `cli/period_cache::cache031_c05_q_is_1_3_or_10` |
| `run --cache-guard` | `cli/period_cache::cache031_c06_guard_is_a_share` `cli/period_cache::a_guard_of_1_replays_nothing` | `cli/period_cache::cache031_c06_guard_is_a_share` |
| `run --shoot` | `cli/shooting::shoot030_c06_first_period_equals_the_settled_run` `cli/shooting::shoot299_c01_first_row_is_the_row_one_period_later` | `cli/shooting::shoot030_c11_wrong_period_is_no_silent_success` `cli/shooting::shoot299_c02_the_old_current_is_rejected` |
| `run --shoot auto` | `cli/shooting_auto::shoot173_c03_same_solution_as_with_the_period` | `cli/shooting_auto::a_period_that_is_slightly_off_is_refused` `cli/shooting_auto::a_part_of_the_period_is_not_taken` |
| `run --shoot-iter` | `cli/shooting::limits_can_be_changed` | `cli/shooting::shoot030_c04_one_iteration_is_too_few` |
| `run --shoot-tol` | `cli/shooting::limits_can_be_changed` | `cli/shooting::wrong_values_and_options` |
| `run --progress` | `cli/progress::prog019_c01_c09_c11_c13_buck_with_pattern` | `cli/progress::prog019_c02_unknown_mode_is_e0340` |
| `run --progress-interval` | `cli/progress::prog019_c05_c06_lines_never_go_back` | `cli/progress::prog019_c03_interval_must_be_positive` |
| `run --ratings` | `cli/ratings::c1_c4_power_above_the_limit_gives_a_row_and_exit_0` | `cli/ratings::option_needs_one_of_its_values` |
| `run --strict` | `cli/comm_cmd::c7_violations_are_listed_and_the_exit_code_stays` | `cli/comm_cmd::c8_strict_ends_with_e0800` |
| `run --fft-out` | `cli/fft::c4_the_spectrum_as_a_file` | `cli/fft::c10_a_file_without_a_spectrum` |
| `run --thin` | `cli/compact_results::thinning_drops_rows_keeps_edges_and_tells_the_counts` | `cli/compact_results::bad_options_are_usage_errors` |
| `run --cache` | `cli/cache::second_run_is_a_hit_with_the_same_output` | `cli/cache::changes_that_can_change_values_are_misses` |
| `run --no-cache` | `cli/cache::second_run_is_a_hit_with_the_same_output` | `cli/cache::no_cache_folder_without_the_option` |
| `run --reuse` | `cli/cache::reuse_takes_a_file_whose_start_drops_no_row` | `cli/cache::reuse_refuses_a_file_without_the_rows_before_the_start` |
| `run --jobs` | `cli/step::jobs_do_not_change_the_output` | `cli/step::step_errors` |
| `run -o <dir>/` | `cli/many_runs::c2_one_file_per_run` | `cli/many_runs::c4_a_file_in_place_of_the_folder_is_an_error` |
| RAM budget of `--jobs` | `cli/many_runs::c1_c5_the_budget_limits_the_runs_at_once` `cli/many_runs::written_results_leave_the_memory` | `cli/many_runs::c6_c8_notice_only_for_a_budget_below_one_result` `cli/many_runs::waiting_results_stay_in_the_budget` |
| `--timing` of several runs | `cli/many_runs::c3_timing_gives_a_record_per_run_and_the_sum` | `cli/many_runs::c7_a_single_run_has_one_record` |
| `run --live` | `cli/live::c1_c3_c4_c5_c6_stream_on_standard_output` | `cli/live::c8_c9_c10_errors` `cli/live::the_first_run_cannot_be_built` `cli/live::no_run_can_be_built` |
| `lohuwika live` | `cli/live_board::c1_c8_a_moved_capacitor_gives_one_line_per_check` `cli/live_board::ctrl_c_ends_the_program` `cli/live_board::a_closed_output_ends_the_program` | `cli/live_board::c3_wrong_command_lines` `layout/live::no_track_and_a_stop_give_an_error` |
| `live --live` | `cli/live_board::chosen_checks_and_a_file_as_target` `cli/live_board::a_reader_of_the_port_gets_the_lines` | `cli/live_board::c3_wrong_command_lines` |
| `live --checks` | `cli/live_board::chosen_checks_and_a_file_as_target` | `cli/live_board::c3_wrong_command_lines` |
| `live --config` | `cli/live_board::chosen_checks_and_a_file_as_target` | `cli/live_board::c3_wrong_command_lines` |
| `live --netlist` | `cli/live_board::c4_c7_a_longer_trace_has_a_larger_drop` | `cli/live_board::c5_elements_that_are_not_in_the_netlist` |
| `live --mc` | `cli/live_board::c4_c7_a_longer_trace_has_a_larger_drop` | `cli/live_board::c3_wrong_command_lines` |
| `live --mc`: `.tol` of a part parameter, warnings of the netlist | `cli/live_board::t366_tolerance_of_a_part_parameter` `cli/live_board::t366_warnings_of_the_import` | `cli/live_board::t366_tolerance_of_a_part_parameter` `cli/live_board::t366_warnings_of_the_import` |
| `live --seed` | `cli/live_board::c4_c7_a_longer_trace_has_a_larger_drop` | `cli/live_board::c3_wrong_command_lines` |
| `live --jobs` | `cli/live_board::ctrl_c_ends_the_program` | `cli/live_board::c3_wrong_command_lines` |
| `live --library` | `cli/live_board::parts_of_a_library_in_the_netlist` | `cli/live_board::c3_wrong_command_lines` |
| `run --mc` | `cli/tolerance::monte_carlo_divider` | `cli/tolerance::tolerance_errors` |
| `run --mc`, `--wc`, `.step`: `--ac-format`, `--noise-detail`, `--strict` | `cli/many_runs::t367_unused_options_are_refused` | `cli/many_runs::t367_unused_options_are_refused` |
| `run --seed` | `cli/tolerance::seed_decides_the_values` | `cli/usage_errors::seed_needs_a_whole_number_and_monte_carlo` |
| `run --wc` | `cli/tolerance::worst_case_corners` | `cli/tolerance::tolerance_without_tran_fails` |
| `run --fixed-step` | `cli/fixed_step_ramp::c1_fixed_step_ramp_into_threshold_runs_and_hits_the_crossing` | `cli/fast_mode::c17_fast_and_fixed_step_exclude_each_other` |
| `run --fast` | `cli/fast_mode::c1_levels_run_and_fast_alone_is_level_2` | `cli/fast_mode::c3_bad_level_is_a_usage_error_and_writes_nothing` |
| `run`: options that need `.tran` | `cli/tran_options::t323_with_tran_as_before` `cli/tran_options::t323_other_options_stay` | `cli/tran_options::t323_reuse_needs_a_tran` `cli/tran_options::t323_options_without_effect_are_refused` |
| `run --fast`: amplitude and period | `cli/fast_drift::c1_a_lossless_tank_keeps_amplitude_and_frequency` | `cli/fast_drift::c2_a_drifting_run_is_found` |
| `run --max-step` | `cli/fast_mode::c7_largest_step_without_tmax_and_by_hand` | `cli/fast_mode::c8_bad_max_step_is_a_usage_error` |
| `run --max-steps` | `cli/max_steps::r1_large_max_steps_runs_adaptive_and_fixed` | `cli/max_steps::r3_invalid_values_are_usage_errors` |
| `run --max-ram` | `cli/max_ram::a_small_budget_spills_and_gives_the_same_csv` `cli/record_on_fail::the_budget_does_not_change_the_output` | `cli/max_ram::invalid_sizes_give_e1070` `cli/record_on_fail::rows_above_the_budget_go_to_the_temporary_file` |
| `run --threads` | `cli/threads::every_thread_count_gives_the_same_output` | `cli/threads::threads_option_needs_a_positive_integer_or_auto` |
| `run --timing` | `cli/timing::timing_is_one_json_line_and_leaves_the_csv_unchanged` | `cli/timing::timing_takes_no_value_and_a_failed_run_keeps_its_error` |
| `run --noise-detail` | `cli/noise_analysis::c4_bipolar_stage_with_the_parts` | `cli/noise_analysis::options_and_files` |
| `run --hb-time` | `cli/harmonic_balance::c3_waveform_of_one_period` | `cli/harmonic_balance::hb_time_needs_the_analysis_and_a_file` |
| `run --ac-format` | `cli/ac_analysis::c5_real_and_imaginary_part` | `cli/ac_analysis::c11_unknown_format` |
| `run --op-out` | `cli/op::c3_c8_op_out_writes_the_file_and_keeps_the_transient` | `cli/op::unwritable_op_out_is_an_error` |
| `run --report` | `cli/report::c1_passing_run_json_validates` | `cli/report::c7_unknown_format_is_e1010` |
| `run --report html` | `cli/html_report::c1_c3_c9_one_page_with_the_checks` | `cli/html_report::c5_c11_the_netlist_is_escaped` |
| `run --report-signals` | `cli/html_report::c10_currents_have_the_unit_ampere` | `cli/html_report::c7_an_unknown_signal_is_e1015` |
| `run --library` | `cli/library_parts::lib010_c01_divider` | `cli/library_parts::lib010_c17_no_library` |
| `run --cosim` | `cli/cosim::c01_handshake_and_run` | `cli/cosim::c02_config_without_address` |
| `run --events` | `cli/cosim::t146_c2_all_events_are_in_the_file` | `cli/cosim::c19_no_events_file_without_option` |
| `run --power` | `cli/power::c03_c14_state_change` | `cli/power::c13_stimulus_file_errors` |
| `robust` with `.step` | `cli/robust::t324_c1_c2_steps_are_refused` | `cli/robust::t324_c1_c2_steps_are_refused` |
| `robust --faults` | `cli/robust::c1_open_and_short_of_both_resistors_break_the_check` | `cli/robust::unknown_fault_and_usage_errors` |
| `robust --drift` | `cli/robust::drift_of_60_percent_breaks_the_check` | `cli/robust::c3_drift_out_of_range_is_e1313` |
| `robust --parts` | `cli/robust::parts_limits_the_faults` | `cli/robust::c4_unknown_part_is_e1312` |
| `robust --json` | `cli/robust::c7_json_is_valid_and_summary_printed` | `cli/robust::c8_schema_rejects_a_missing_required_field` |
| `robust --threads` | `cli/robust::c10_json_is_the_same_for_1_and_8_threads` | `cli/robust::c11_zero_threads_is_e1314` |
| `import asc --output` | `cli/import_asc::c1_c6_c7_c13_rc_low_pass_runs` | `cli/import_asc::wrong_command_lines` |
| `import asc`: models of included files | `cli/import_asc::asc266_c1_c2_model_of_an_included_file` | `cli/import_asc::asc266_included_file_that_cannot_be_read` |
| `import asc`: names and numbers | `cli/import_asc::asc266_c5_letter_as_decimal_point` | `cli/import_asc::asc266_c3_names_like_numbers_stay` |
| `import asc`: nets like keywords | `cli/import_asc::asc280_c1_nets_like_keywords` | `cli/import_asc::asc280_c2_keyword_forms` |
| `import asc`: `.ac` and `.meas ac` | `cli/import_asc::t303_c1_ac_runs` | `cli/import_asc::t303_c2_unsupported_lines_next_to_ac` |
| `import asc`: `.noise`, `.pz` | `cli/import_asc::t326_c1_noise_runs` `cli/import_asc::t326_pole_zero_runs` | `cli/import_asc::t326_c2_unsupported_lines_next_to_noise` |
| `import asc`: `.hb`, `K`, `F` | `cli/import_asc::t369_c1_harmonic_balance_runs` `cli/import_asc::t369_c3_coupling_and_current_source` | `cli/import_asc::t369_c2_measurement_next_to_harmonic_balance` `cli/import_asc::t369_c4_c5_what_run_refuses` |
| `.hb`: delayed `wifi` and `rfam`, sine without a frequency, unused tables | `cli/harmonic_balance::t370_c1_delayed_interference` `cli/harmonic_balance::t370_c4_c5_unused_tables` | `cli/harmonic_balance::t370_c3_sine_without_a_frequency` `cli/harmonic_balance::a_solution_the_circuit_leaves_is_no_result` |
| `import asc --symbols` | `cli/import_asc::c4_symbol_file_next_to_the_schematic` | `cli/import_asc::wrong_command_lines` |
| `import kicad --output` | `cli/import_kicad::c1_r8_example_runs_like_the_hand_written_netlist` | `cli/import_kicad::c11_output_is_never_a_kicad_file` |
| `import kicad`: nets as KiCad 10 | `cli/import_kicad::c2_c3_every_reference_list_equals_kicad` | `cli/import_kicad::c3_crossing_wires_without_junction_are_two_nets` |
| `import kicad`: ground `GND` and `0` | `cli/import_kicad::c14_labels_gnd_and_0_are_one_node` | `cli/import_kicad::c14_labels_gnd_and_0_are_one_node` |
| `comm check --protocol` | `cli/comm::c1_rate_inside_the_limit` | `cli/comm::c10_unknown_protocol_or_mode` |
| `comm check --mode` | `cli/comm::c1_rate_inside_the_limit` | `cli/comm::c10_unknown_protocol_or_mode` |
| `comm check --tx-baud` | `cli/comm::c1_rate_inside_the_limit` | `cli/comm::wrong_command_lines` |
| `comm check --rx-baud` | `cli/comm::c1_rate_inside_the_limit` | `cli/comm::wrong_command_lines` |
| `comm check --config` | `cli/comm::c5_override_with_reason_and_notice` | `cli/comm::c6_wrong_overrides` |
| `comm check --json` | `cli/comm::c5_override_with_reason_and_notice` | `cli/comm::c2_rate_outside_of_the_limit` |
| `emi --probe` | `cli/emi::c2_c4_detectors_agree_on_a_sine` | `cli/emi::c6_c9_c10_errors` |
| `emi --detector` | `cli/emi::own_limit_file_and_chosen_detectors` | `cli/emi::wrong_command_lines` |
| `emi --limit` | `cli/emi::c5_c7_c16_limit_of_class_b` | `cli/emi::c6_c9_c10_errors` |
| `emi --period` | `cli/emi::c2_c4_detectors_agree_on_a_sine` | `cli/emi::c17_short_run_has_no_quasi_peak` |
| `emi --json` | `cli/emi::c5_c7_c16_limit_of_class_b` | `cli/emi::wrong_command_lines` |
| `emi --png` | `cli/emi::c5_c7_c16_limit_of_class_b` | `cli/emi::wrong_command_lines` |
| `fit --library` | `cli/fit::fit013_c01_true_values_are_found` | `cli/fit::fit013_wrong_command_lines` |
| `fit --measurement` | `cli/fit::fit013_c01_true_values_are_found` | `cli/fit::fit013_wrong_command_lines` |
| `fit --param` | `cli/fit::fit013_c01_true_values_are_found` | `cli/fit::fit013_c18_wrong_bounds` |
| `fit --target` | `cli/fit::fit013_c01_true_values_are_found` | `cli/fit::fit013_c04_unknown_column_and_probe` |
| `fit --weight` | `cli/fit::fit013_weights` | `cli/fit::fit013_wrong_command_lines` |
| `fit --max-iter` | `cli/fit::fit013_c09_converged` | `cli/fit::fit013_c10_no_convergence` |
| `fit --output` | `cli/fit::fit013_c08_report` | `cli/fit::fit013_c21_report_that_cannot_be_written` |
| `fit --write-params` | `cli/fit::fit013_c13_c14_file_with_the_values` | `cli/fit::fit013_wrong_command_lines` `cli/fit::t323_values_that_cannot_be_written_are_refused_first` |
| `fit rational --order` | `cli/fit::orders_beside_the_true_one` | `cli/fit::wrong_command_lines` |
| `fit rational --output` | `cli/fit::c4_c5_model_beside_the_circuit_in_a_transient` | `cli/fit::output_equal_to_the_input_is_refused` |
| `fit rational --form` | `cli/fit::c4_c5_sines_match_the_data` | `cli/fit::wrong_command_lines` |
| `fit rational --kind` | `cli/fit::c4_c5_sines_match_the_data` | `cli/fit::wrong_command_lines` |
| `fit rational --passive` | `cli/fit::c6_passive_model_of_a_capacitor` | `cli/fit::c7_model_that_is_not_passive_is_reported` |
| `layout --config` | `layout/config_baseline::c4_default_config_next_to_the_board` | `layout/config_baseline::invalid_config_values` |
| `layout --group` | `layout/config_baseline::c4_group_limits_the_entries` | `layout/config_baseline::c4_unknown_group` |
| `layout`, name of a `[[group]]` | `layout/config_baseline::c9_group_baseline_has_its_own_file` | `layout/config_baseline::ctl306_c01_group_name_that_leaves_the_folder` `layout/config_baseline::group_names_that_are_no_file_name` |
| `layout --json` | `layout/info::c7_same_input_gives_byte_identical_json_equal_to_the_golden_file` | `layout/info::c8_unfixed_float_format_would_be_caught` |
| `layout --detail` | `layout/info::c12_summary_shortens_lists_to_10` | `cli/layout_cli::layout_usage_errors` |
| `layout --save-baseline` | `layout/config_baseline::c9_baseline_compare_after_moving_a_footprint` | `layout/config_baseline::baseline_that_cannot_be_written_is_e0708` |
| `layout --compare` | `layout/config_baseline::c9_baseline_compare_after_moving_a_footprint` | `layout/config_baseline::c10_compare_without_baseline` |
| `layout --loss-out` | `layout/dc::loss_file_and_png` | `layout/dc::loss_file_that_cannot_be_written_is_e0904` |
| `layout --png` | `layout/dc::loss_file_and_png` | `layout/dc::png_and_loss_out_need_the_dc_tool` |
| `layout --png-dir` | `layout/field::png_dir_holds_one_image_per_layer` | `layout/field::png_dir_that_cannot_be_created_is_e0942` |
| `layout --suggest` | `layout/kelvin::c12_c13_suggestions_for_the_config` | `layout/kelvin::c12_c13_suggestions_for_the_config` |
| `layout --dc` | `layout/kelvin_dc::c1_a_good_tap_measures_the_shunt` `layout/kelvin_dc::a_turned_measuring_part_has_the_same_error` | `layout/kelvin_dc::wrong_entries_and_options` |
| `layout --nets` | `layout/loops::c11_c14_pads_of_nets_for_the_config` | `layout/loops::options_belong_to_their_tool` |
| `layout --sim` | `layout/loops::c9_slope_of_the_current_from_a_simulation` | `layout/loops::c10_missing_signal_and_broken_result_file` |
| `layout --assign` | `layout/decoupling::c4_assigned_entries_are_saved_in_the_config` | `layout/decoupling::c5_bad_assign_values` |
| `layout --reference` | `layout/reference_layout::c9_c10_a_capacitor_away_from_its_reference_position` `layout/reference_layout::reference_position_on_the_back` | `layout/reference_layout::reference_without_a_usable_part` `cli/layout_cli::reference_through_the_cli` |
| `layout --apply` | `mcp/layout_apply::c1_c2_c6_both_capacitors_go_to_their_places` `mcp/layout_apply::c7_c13_tracks_that_have_to_be_routed_again` | `mcp/layout_apply::c5_c11_c12_a_place_that_is_not_free` `mcp/layout_apply::c9_wrong_options` `mcp/layout_apply::other_reasons_to_stay` |
| `layout --dry-run` | `mcp/layout_apply::c4_dry_run_only_lists` | `mcp/layout_apply::c9_wrong_options` `mcp/layout_apply::c10_dry_run_with_a_blocked_move` |
| `layout --save-config` | `layout/decoupling::saved_entries_are_added_to_a_config` | `layout/decoupling::a_config_that_cannot_be_written_is_e0705` `layout/decoupling::a_failed_call_does_not_save_the_config` |
| `layout --victims` | `cli/layout_cli::stray_through_the_cli` `layout/stray::c8_unknown_victim_net` | `layout/stray::c8_unknown_victim_net` `layout/stray::wrong_entries_and_options` |
| `layout --t-end` | `layout/thermal::c5_without_tempco_the_currents_stay` | `layout/thermal::options_belong_to_the_tool` `cli/layout_cli::thermal_through_the_cli` |
| `layout --steady` | `layout/thermal::c11_without_heat_the_board_has_the_temperature_of_the_air` | `layout/thermal::c12_a_closed_board_stores_all_heat` `layout/thermal::options_belong_to_the_tool` |
| `layout --csv` | `layout/thermal::c6_c15_c18_images_only_on_request_and_a_column_per_pad` | `layout/thermal::files_that_cannot_be_written_are_e0904` |
| `layout --png-every` | `layout/thermal::c6_c15_c18_images_only_on_request_and_a_column_per_pad` | `layout/thermal::options_belong_to_the_tool` `layout/thermal::setup_errors_are_e0903` |
| `layout --netlist` | `layout/coil::netlist_has_one_subcircuit_per_coil` `cli/pcb_coils::c13_exported_subcircuit` | `layout/coil::netlist_has_one_subcircuit_per_coil` `cli/pcb_coils::board_and_config_are_inputs` |
| `layout --view` | `cli/layout_cli::field_through_the_cli_writes_view_png_and_json` | `layout/field::write_errors_are_e0942_and_options_belong_to_their_tool` |
| `layout --ref-net` | `layout/field::ref_net_option_wins_over_the_config` | `layout/field::reference_net_sets_zero_and_unsolved_net_is_e0941` |
| `layout --ipc-check` | `layout/dc_ipc::c1_c2_c10_current_and_width_of_a_straight_track` | `layout/dc_ipc::other_tools_refuse_the_check` |
| `layout --strict` | `layout/dc_ipc::c3_c4_c5_narrow_track_is_a_finding_and_strict_exits_3` | `cli/layout_cli::ipc_check_options_and_exit_codes` |
| `layout dc`, `layout coil`: board without a thickness | `layout/coil::t372_board_without_a_real_thickness` | `layout/coil::t372_board_without_a_real_thickness` `layout/thermal::setup_errors_are_e0903` |
| `layout --delta-t` | `cli/layout_cli::ipc_check_options_and_exit_codes` | `layout/dc_ipc::c7_delta_t_out_of_range_is_e0960` |
| `layout --freq` | `cli/layout_cli::hf_through_the_cli` `layout/hf::c14_log_list_gives_one_result_per_point` `cli/layout_cli::field_freq_through_the_cli` `layout/emc::default_list_and_views_of_r1` | `layout/hf::freq_belongs_to_hf_and_hf_needs_it` `cli/layout_cli::hf_through_the_cli` `layout/emc::freq_belongs_to_hf_and_field` `layout/emc::c8_empty_frequency_list_is_e0944_and_writes_nothing` |
| `[hf]` of the layout config | `layout/hf::hf_config_section` | `layout/hf::hf_config_section` |
| `lohuwika layout peec` | `layout/prima::c1_twenty_states_of_two_ports_within_half_a_db` `cli/prima::c5_step_response_of_the_reduced_model_matches_the_network` | `cli/prima::c6_too_small_model_fails_the_step_comparison` `layout/prima::c6_two_states_report_more_than_3_db` |
| `layout --reduce` | `cli/layout_cli::peec_through_the_cli` `layout/prima::c1_twenty_states_of_two_ports_within_half_a_db` | `layout/prima::fmax_and_usage_errors` `layout/prima::c2_order_of_the_network_size_is_e1140` |
| `layout --ports` | `cli/layout_cli::peec_through_the_cli` `layout/prima::c1_full_network_equals_hf` | `layout/prima::c7_unknown_port_is_e1141` `layout/prima::wrong_port_lists_are_e1143` |
| `layout --fmax` | `cli/layout_cli::peec_through_the_cli` `layout/prima::fmax_and_usage_errors` | `layout/prima::fmax_and_usage_errors` |
| `report --pdf` | `cli/pdf_report::c1_report_of_an_example_is_a4_with_embedded_fonts_and_all_checks` | `cli/pdf_report::c2_unwritable_output_gives_e1301_and_no_file` |
| `report --checks` | `cli/pdf_report::c3_config_checks_choose_by_pattern` | `cli/pdf_report::c4_pattern_without_match_gives_e1300` |
| `report --exclude` | `cli/pdf_report::c5_exclude_wins_with_a_notice` | `cli/pdf_report::exclude_of_every_check_gives_e1306` |
| `report --date` | `cli/pdf_report::c11_same_input_gives_identical_bytes` | `cli/pdf_report::project_file_and_its_errors` |
| `report --watch` | `cli/pdf_report::c9_watch_regenerates_after_a_change` | `cli/pdf_report::c10_failed_regeneration_keeps_the_old_pdf` |
| `report --list-checks` | `cli/pdf_report::c8_list_checks_sorted_with_source` | `cli/pdf_report::c16_list_checks_without_results_gives_e1302` |
| `test --test` | `cli/test_cmd::c6_one_test` | `cli/test_cmd::c7_unknown_test` |
| `test --json` | `cli/test_cmd::c14_json_report` | `cli/test_cmd::c15_unknown_probe_json` |
| `test --output` | `cli/test_cmd::c16_output_csv` | `cli/test_cmd::c17_output_needs_one_test` |
| `test --library` | `cli/part_limits::c13_c14_the_test_command_fails_on_a_violated_limit` | `cli/part_limits::the_test_command_takes_ratings_and_library` |
| `test --ratings` | `cli/part_limits::the_test_command_takes_ratings_and_library` | `cli/part_limits::the_test_command_takes_ratings_and_library` |
| `test --filter` | `cli/test_cmd::t025_filter_runs_matching_tests` | `cli/test_cmd::t025_filter_matching_nothing` `cli/test_cmd::t025_filter_and_netlist_usage_errors` |
| `test --netlist` | `cli/test_cmd::t025_netlist_replaces_the_key` | `cli/test_cmd::t025_filter_and_netlist_usage_errors` |
| test report 1.2 `failure.limit` | `cli/test_cmd::t025_failure_has_the_limit` `cli/part_limits::t025_the_test_report_names_the_broken_limit_of_the_part` | `cli/project_sidecar::t025_limit_violations_failure_has_the_allowed_count` |
| `check-project --library` | `cli/project_sidecar::c24_the_example_checks_runs_and_passes_without_touching_kicad` | `cli/project_sidecar::c2_devices_need_a_library_and_the_keys` |
| `check-project --json` | `cli/project_sidecar::c19_check_of_the_clean_example_writes_nothing` | `cli/project_sidecar::c20_check_reports_every_problem_with_its_place` |
| `mech modal --modes` | `cli/mech_cli::c9_json_matches_the_schema_and_one_png_per_mode` | `cli/mech_cli::c10_modes_zero_is_e1331_exit_2` |
| `mech modal --config` | `layout/mech::c5_fixed_holes_give_a_higher_first_frequency_than_pinned` | `layout/mech::invalid_config_is_e1334` |
| `mech modal --json` | `cli/mech_cli::c9_json_matches_the_schema_and_one_png_per_mode` | `cli/mech_cli::c9_schema_check_finds_a_broken_document` |
| `mech modal --png-dir` | `cli/mech_cli::c9_json_matches_the_schema_and_one_png_per_mode` | `cli/mech_cli::c14_image_that_cannot_be_written_is_e1333_and_no_json` `cli/mech_cli::an_image_never_replaces_the_config_or_the_board` `cli/mech_cli::an_image_and_the_json_are_two_files` |
| `route --out` | `route/route::c1_c6_small_board_routes_completely_and_input_stays` | `route/route::c14_out_equal_to_input_is_refused` |
| `route --threads` | `route/route::c9_result_does_not_depend_on_threads` | `cli/route_cli::usage_errors` |
| `route --grid` | `route/route::c1_c6_small_board_routes_completely_and_input_stays` | `route/route::c11_grid_limits` |
| `route --nets` | `route/route::nets_option_routes_only_the_listed_nets` | `route/route::unknown_net_and_bad_config` |
| `route --max-passes` | `cli/route_cli::route_writes_the_routed_board_and_exits_0` | `cli/route_cli::usage_errors` |
| `route --json` | `route/route::json_result_and_progress_lines` | `route/route::files_that_cannot_be_written_are_e1366` |
| `route --progress` | `route/route::json_result_and_progress_lines` | `cli/route_cli::usage_errors` |
| `route --resume` | `route/route::c7_resume_after_pass_2_equals_an_uninterrupted_run` | `route/route::c8_resume_with_the_state_of_another_board` |
| `route --config` | `route/old_name_config::route_config_falls_back_to_the_old_name` | `route/route::unknown_net_and_bad_config` |
| `route --via-pullback` | `route/post::c8_via_pullback_moves_vias_off_pads` | `route/post::c10_via_pullback_on_a_board_without_vias_has_nothing_to_do` `cli/route_cli::a_via_without_a_free_place_stays` |
| `route --zone-vias` | `route/post::c11_zone_vias_one_per_smd_pad_of_gnd` | `route/post::c12_zone_vias_skip_tht_pads_and_nets_without_zone` |
| `route --shield` | `route/post::c13_shield_puts_gnd_vias_between_the_tracks` | `route/post::c14_shield_stays_on_the_stretch_and_keeps_the_tracks` |
| `route --stitch` | `route/post::c6_stitch_gnd_on_the_pitch_inside_the_zone` | `route/post::c7_stitch_on_a_net_without_zone_is_e1365` |

## Netlist, engine, library

|---|---|---|
| project `[[devices]]` on nets | `cli/project_sidecar::c1_a_device_on_nets_is_the_hand_written_card` `cli/project_sidecar::c1_values_in_other_forms_and_features_are_the_hand_written_card` | `cli/project_sidecar::c2_names_values_and_nets_of_devices` |
| project `[[devices]]` on KiCad connector pins | `cli/project_sidecar::c3_connector_pins_are_the_nets_of_the_kicad_export` | `cli/project_sidecar::c4_wrong_connector_pins_and_part_pins` `cli/project_sidecar::c25_open_battery_pin_in_the_example` |
| project device `stimulus`, test `stimulus` | `cli/project_sidecar::c7_drive_in_the_project_file_is_the_stim_line` `cli/project_sidecar::c8_drive_set_twice_and_file_paths_relative_to_the_project` | `cli/project_sidecar::c8_wrong_drives_and_stimuli` |
| test device probes (`fan.speed`, `i(fan.v12)`) | `cli/project_sidecar::c5_device_probe_passes_and_fails_in_its_unit` `cli/project_sidecar::c5_pin_currents_and_inner_nodes_of_devices` | `cli/project_sidecar::c6_unknown_device_signal_and_wrong_unit` `cli/project_sidecar::c6_probe_of_a_device_that_is_not_in_the_file` |
| test `limit_violations` | `cli/project_sidecar::c9_limit_violations_within_the_count_pass` | `cli/project_sidecar::c10_too_many_violations_and_wrong_counts` |
| project `[[sweep]]` | `cli/project_sidecar::c11_sweep_of_a_device_parameter_is_the_step_line` `cli/project_sidecar::c11_sweep_of_a_global_parameter_and_two_sweeps` | `cli/project_sidecar::c12_wrong_sweeps` `cli/project_sidecar::c12_wrong_sweep_forms_and_values` |
| project `[tolerance]` | `cli/project_sidecar::c13_tolerance_is_tol_and_mc` `cli/project_sidecar::c13_worst_case_in_the_file` `cli/project_sidecar::t336_c3_device_parameter_tolerance_is_a_tol_line` | `cli/project_sidecar::c14_wrong_tolerance` `cli/project_sidecar::c14_sweep_and_tolerance_do_not_run_together` |
| `lohuwika test` with `[[sweep]]`, `[tolerance]` | `cli/project_sidecar::c15_test_runs_once_at_nominal_with_one_notice` | `cli/project_sidecar::c16_no_notice_without_sweep_and_tolerance` |
| project `format_version` | `cli/project_sidecar::c21_format_version` | `cli/project_sidecar::c21_format_version` |
| SPICE lexer | `spice/spice_lexer::tokenize_positive` | `spice/spice_lexer::split_assignments_negative` |
| expressions | `spice/spice_expr::semantics` | `spice/spice_expr_errors::parse_errors_match_reference` |
| nested expressions | `spice/spice_expr_depth::thousand_nested_parentheses` | `spice/spice_expr_depth::nesting_beyond_the_limit_is_an_error` |
| `.param` | `spice/spice_netlist_errors::forward_reference_is_resolved` | `spice/spice_netlist_errors::circular_params_are_reported_both_ways` |
| `.include` | `spice/spice_netlist_errors::include_chain_is_followed` | `spice/spice_netlist_errors::missing_include_is_a_report` |
| `.lib` | `spice/spice_netlist::basic` | `spice/spice_netlist_errors::lib_section_selection_and_missing_section` |
| `.subckt`, `X` | `spice/spice_netlist::basic` | `spice/spice_netlist_errors::undefined_subcircuit_is_reported` |
| `.model` | `cli/cli::series_resistance_of_models_through_the_cli` | `spice/spice_netlist_errors::model_missing_closing_parenthesis_is_reported` |
| part element `charge` | `cli/charge::c1_linear_equivalent` `cli/charge::c5_conserves_charge` `cli/charge::c7_miller_plateau` `libcheck/charge::valid_fixture_has_no_message` | `cli/charge::c12_capacitance_off_by_1e_3_is_rejected` `cli/charge::c6_capacitance_times_dv_is_rejected` `cli/charge::c8_no_plateau_without_qgd` |
| `ddt()` in parts | `cli/charge::c3_ddt_in_part` | `cli/charge::c4_ddt_in_a_netlist_is_e0500` `libcheck/charge::ddt_in_q_is_e0082` |
| `.tran` | `spice/spice_import::tran_tstart_and_tmax_are_mapped` | `spice/spice_import::tstart_must_be_below_tstop` |
| `.dc` | `cli/dc_sweep::c1_c5_c9_divider` `cli/loads::dc_sweep_that_stops_without_earlier_errors_has_one_error` | `cli/dc_sweep::malformed_lines` `cli/loads::dc_sweep_that_stops_tells_the_errors_of_the_points_before` |
| `.dc` | `cli/dc_sweep::c1_c5_c9_divider` | `cli/dc_sweep::malformed_lines` |
| `.ac` | `cli/ac_analysis::c1_low_pass` | `cli/ac_analysis::malformed_lines` |
| `.ac`: nets that a part shorts to ground | `cli/ac_analysis::t311_c1_a_value_for_every_name` | `cli/ac_analysis::t311_c2_the_net_itself_and_signals_behind_it` |
| `.loop` | `cli/loop_gain::c3_phase_margin_of_60_degrees` | `cli/loop_gain::malformed_lines` `cli/loop_gain::c9_unknown_probe` |
| `.loop`: margins with few points | `cli/loop_gain::t327_c2_ten_points_per_decade` | `cli/loop_gain::t327_c1_few_points_give_the_right_margins` |
| `.ac`: start values of parts, `time > 0` | `cli/ac_analysis::t301_c1_the_angle_of_the_motor_follows_the_speed` | `cli/ac_analysis::t301_a_law_without_a_solution_is_e1162` |
| `.ac`: two `ac` values on a source line | `cli/ac_analysis::t302_c1_the_last_ac_value_counts` | `cli/ac_analysis::t302_c2_wrong_second_ac_value` |
| `.meas ac` | `cli/ac_analysis::c6_c12_measurements` | `cli/ac_analysis::malformed_lines` |
| `.noise` | `cli/noise_analysis::c1_c8_thermal_noise_of_a_resistor` | `cli/noise_analysis::malformed_lines` |
| `.noise`: gain that is only rounding | `cli/noise_analysis::t327_c4_a_gain_of_minus_200_db_stays` | `cli/noise_analysis::t327_c3_a_gain_of_rounding_is_none` |
| `.temp` | `cli/temperature::c1_line_and_option` `spice/temperature::temper_in_expressions` | `cli/temperature::c2_below_absolute_zero` `cli/temperature::c3_two_lines` |
| `.dc temp` | `cli/temperature::dc_sweep_of_the_temperature` | `cli/temperature::dc_sweep_of_the_temperature` |
| Resistor `tc1`, `tc2`, `tnom` | `spice/temperature::c1_c13_resistor` | `spice/temperature::wrong_values` |
| Diode over the temperature | `spice/temperature::c4_c5_reverse_current_of_a_diode` `spice/temperature::diode_parameters_and_forward_voltage` | `spice/temperature::wrong_values` |
| MOSFET over the temperature | `spice/temperature::c6_c7_mosfet` `spice/temperature::pmos_has_the_other_sign` | `spice/temperature::c6_c7_mosfet` |
| Elements and `temp` of a part over the temperature | `spice/temperature::elements_of_a_part` `spice/temperature::c8_c14_temp_in_a_part` | `cli/temperature::part_with_its_own_temperature` |
| Die temperature of a power monitor | `cli/temperature::power_monitor_measures_the_circuit_temperature` | `cli/temperature::power_monitor_measures_the_circuit_temperature` |
| `.pz` over the temperature | `cli/temperature::poles_follow_the_temperature` | `cli/temperature::poles_follow_the_temperature` |
| Charge elements and `ddt()` over the temperature | `spice/temperature::charge_of_a_part` | `spice/temperature::charge_of_a_part` |
| Diode breakdown over the temperature | `spice/temperature::breakdown_voltage_stays` | `spice/temperature::breakdown_voltage_stays` |
| Tolerance of a part parameter over the temperature | `cli/temperature::tolerance_of_a_part_parameter` | `cli/tolerance::t336_c2_wrong_part_targets` |
| Notice about devices without a temperature | `cli/temperature::devices_without_a_temperature` | `cli/temperature::devices_without_a_temperature` |
| `.pz` | `cli/pole_zero::c1_low_pass` `cli/pz_cmd::a_certain_list_has_no_message` | `cli/pole_zero::malformed_lines` `cli/pz_cmd::a_root_that_is_not_certain_says_how_far` `cli/pz_cmd::rounding_hides_on_each_side` |
| `.hb` | `cli/harmonic_balance::c1_low_pass` `core/sim/circuit/hb/tests::every_kind_of_part_equals_a_long_transient` | `cli/harmonic_balance::malformed_lines` `cli/harmonic_balance::c5_two_harmonics_are_too_few_for_the_clipper` |
| `.op` | `cli/op::c1_divider` | `cli/op::op_with_arguments_is_an_import_error` |
| `.ic` | `cli/ic::rc_charges_from_zero_and_discharges_from_its_initial_voltage` | `spice/spice_import::ic_on_unknown_node_is_rejected` |
| `.options` | `spice/spice_import::options_set_tolerances_and_method` | `spice/spice_import::unknown_option_is_rejected` |
| `.options linexact` | `spice/spice_import::linexact_option_switches_exact_linear_steps` `core/linexact::rc_pulse_follows_closed_solution` `core/golden::golden_cases_with_linexact` | `spice/spice_import::wrong_linexact_value_is_rejected` `core/linexact::floating_capacitor_loop_is_not_eligible` `core/linexact::diode_is_not_eligible` `core/linexact::every_kind_of_element_names_its_reason` `core/linexact::the_number_of_unknowns_has_a_limit` `core/linexact::a_step_without_a_matrix_exponential_is_an_error` |
| `.options reduce` | `spice/spice_import::reduce_option_switches_the_merge_of_elements` `cli/reduce::all_columns_stay_and_the_notice_tells_what_was_merged` `core/reduce::merges_resistors_in_series` `core/reduce::merges_capacitors_in_parallel_in_both_directions` | `spice/spice_import::wrong_reduce_value_is_rejected` `cli/reduce::another_value_is_an_error` `cli/reduce::a_named_signal_keeps_the_node` `core/reduce::stays_with_a_third_connection` `core/reduce::stays_when_only_leakage_holds_the_node` |
| `.probe` | `cli/pin_current::same_as_zero_volt_source` | `cli/pin_current::c2_c3_unknown_instances_and_pins_are_errors` |
| `.save` | `cli/compact_results::save_keeps_time_and_the_chosen_columns` | `cli/compact_results::save_syntax_errors` |
| `.step` | `cli/step::linear_step_gives_one_run_per_value` | `cli/step::step_errors` `cli/test_cmd::a_netlist_with_steps_is_an_error` |
| `.tol` | `cli/tolerance::capacitor_default_tolerance` | `spice/netlist/tolerance::errors` |
| `.tol` of a part parameter | `cli/tolerance::t336_c1_part_parameter_in_monte_carlo` `cli/tolerance::t336_worst_case_of_a_part_parameter` | `cli/tolerance::t336_c2_wrong_part_targets` `spice/netlist/tolerance::part_parameter_errors` |
| `.meas` | `cli/measure::c1_c3_c5_c9_measurements_of_the_rc_step` | `cli/measure::syntax_errors_are_e1002` |
| `.meas` with an expression | `cli/measure::every_function_takes_an_expression` | `cli/measure::expression_errors_name_the_reason` |
| `.fft` | `cli/fft::c1_a_second_harmonic_of_one_percent` | `cli/fft::wrong_lines_stop_before_the_run` |
| `.meas` of a spectrum figure | `cli/fft::c8_c9_figures_as_measurements_with_limits` | `cli/fft::wrong_lines_stop_before_the_run` |
| `.check` | `cli/measure::c1_c3_c5_c9_measurements_of_the_rc_step` | `cli/measure::c10_failed_check_exits_3_with_e1001_last` |
| R, C, L | `core/invariants::tellegen_rlc` | `core/coverage::passive_element_negative_paths` |
| coupled inductors | `core/invariants::tellegen_transformer` | `core/inductor_types::c6_coupling_of_one_is_e1371` |
| `coupling` of a library part | `cli/coupled_inductor::c1_winding_2_has_k_times_the_voltage` | `cli/coupled_inductor::c3_a_part_with_one_inductor_is_refused` `libcheck/cli::coupling_without_two_inductors_is_e1371` |
| `when_disabled = "short"` of a nested part | `cli/nested_part_short::c1_named_nodes_are_shorted_as_a_list` `libcheck/nested_part_short::short_with_two_nodes_is_accepted` | `cli/nested_part_short::c2_part_with_three_pins_is_e0042` `libcheck/nested_part_short::short_with_another_number_of_nodes_is_refused` |
| `l_vs_current` of a library part | `cli/inductor_tables::c1_the_current_follows_the_flux_of_the_table` | `cli/inductor_tables::c3_coupled_windings_use_the_table_without_a_warning` `cli/inductor_tables::c3_a_table_for_two_inductors_gives_a_warning` |
| bead tables of a library part | `cli/inductor_tables::c2_bead_impedance_of_the_tables` | `cli/inductor_tables::c3_bead_tables_in_a_transient_give_a_warning` `cli/inductor_tables::c3_bead_with_another_model_gives_a_warning` |
| inductor tables in `.loop` | `cli/inductor_tables::the_loop_gain_uses_the_tables` | `cli/inductor_tables::the_loop_gain_uses_the_tables` |
| inductor tables in `.pz` | `cli/inductor_tables::poles_with_the_inductance_at_the_operating_point` `cli/inductor_tables::poles_of_a_filter_with_a_bead_are_those_of_its_model` `cli/inductor_tables::poles_of_a_bead_with_l_vs_current` | `cli/inductor_tables::pole_zero_messages_of_other_parts` |
| inductor types (table, bead, spiral) | `core/inductor_types::c3_saturable_inductor_integrates_the_flux_of_the_table` | `core/inductor_types::bead_with_bad_table_is_rejected` |
| V and I sources, waveforms | `core/coverage::waveform_positive_paths` | `core/coverage::waveform_validation_negative_paths` |
| E and G sources | `spice/spice_import::controlled_gain_source_runs_with_the_expected_output` | `spice/spice_netlist_errors::controlled_elements_not_supported_are_reported` |
| B sources | `core/coverage::behavioural_expression_positive_paths` | `core/coverage::behavioural_negative_paths` |
| `K` lines (coupled inductors in a netlist) | `cli/netlist_k_f::c1_secondary_takes_k_times_the_primary_voltage` `spice/netlist_k_f::c5_k_transient_matches_ngspice` `spice/netlist_k_f::k_and_f_in_subcircuits_with_params` `cli/netlist_k_f::k_couples_a_coil_of_a_board` | `cli/netlist_k_f::c2_bad_k_lines_are_rejected` `spice/netlist_k_f::c6_other_k_leaves_the_band` `cli/netlist_k_f::c1_without_k_the_secondary_stays_at_zero` |
| `F` lines (current-controlled current source) | `cli/netlist_k_f::c3_f_mirrors_twice_the_sensed_current` `cli/netlist_k_f::c3_f_in_op_and_ac` `spice/netlist_k_f::f_transient_matches_ngspice` | `cli/netlist_k_f::c4_bad_f_lines_are_rejected` `spice/netlist_k_f::f_ac_matches_ngspice` |
| B sources from a tape (`behavioural_current_tape`, `behavioural_voltage_tape`) | `core/formula_tape::tape_and_closure_give_the_same_bits` `core/formula_tape::tape_formulas_are_within_the_limit_of_the_general_solver` | `core/formula_tape::a_wrong_tape_is_refused_and_adds_nothing` |
| formulas in the loops of the compiled solver | `cli/formula_loops::suite_circuits_give_the_csv_of_the_interpreter` `cli/formula_loops::a_formula_outside_the_loops_is_named_in_timing` | `cli/formula_loops::edge_values_give_what_the_interpreter_gives` `core/formula_tape::a_curve_stays_in_the_interpreter_with_its_reason` |
| `params` of a nested part | `cli/nested_part_values::right_values_reach_the_nested_part` | `cli/nested_part_values::wrong_values_stop_the_run` |
| words and limits in `params` of a nested part | `cli/nested_part_words::c1_c4_nested_part_equals_the_part_on_a_line` `libcheck/nested_part_words::c1_words_are_accepted` | `cli/nested_part_words::c2_c3_wrong_values_stop_the_run` `libcheck/nested_part_words::c2_unknown_words_are_refused` `libcheck/nested_part_words::c3_constants_outside_of_the_limits_are_refused` |
| mains, interference and load sources | `cli/interference::mains_rms_and_frequency_into_1k` | `cli/interference::invalid_interference_arguments_are_e1341` |
| diode, bipolar transistor | `core/coverage::diode_and_transistor_positive_paths` | `core/coverage::diode_and_transistor_negative_paths` |
| MOSFET | `core/correctness::nmos_load_line_matches_oracle` | `core/finite_params::c1_nmos_rejects_each_non_finite_parameter` |
| voltage controlled switch | `core/models::switch_levels_and_hysteresis` | `core/coverage::switch_gate_driver_and_led_negative_paths` |
| gate driver | `core/models::gate_driver_levels_and_delays` | `core/coverage::switch_gate_driver_and_led_negative_paths` |
| LED curve | `core/models::led_curve_matches_formula_and_temperature` | `core/finite_params::c4_led_curve_rejects_infinite_k_s_p` |
| pin bridge | `core/pin_bridge::edges_pwm_and_hysteresis` | `core/pin_bridge::negative_inputs_are_rejected_with_messages` |
| operating point | `core/operating_point::c4_operating_point_equals_the_transient_start` | `core/operating_point::not_converged_names_the_node` |
| part ratings (`vmax`, `imax`, `pmax`, `pavg`) | `cli/ratings::c1_c4_power_above_the_limit_gives_a_row_and_exit_0` | `cli/ratings::c11_exactly_the_limit_is_no_violation` |
| `[ratings]` of a library part | `cli/ratings::c7_a_library_part_with_ratings_is_checked` | `cli/ratings::c8_a_negative_rating_of_a_part_is_refused` |
| `asin`, `acos` in part files | `spice/parts/expr::asin_and_acos_inside_are_unchanged` | `cli/loads::asin_and_acos_of_a_voltage_at_and_beyond_one` |
| load branches and curves of a library part | `cli/loads::lib011_c03_c24_constant_power_and_its_column` | `cli/loads::values_the_engine_refuses` |
| `min`, `max` of a signal | `cli/signal_state_limit::c1_the_signal_stops_at_its_limits` | `cli/signal_state_limit::c2_without_limits_the_state_winds_up` |
| `[[limits]]` of a library part | `cli/part_limits::c3_c4_a_limit_with_when_counts_only_while_it_is_true` | `cli/part_limits::c5_c6_a_violation_counts_only_when_it_is_longer_than_min_time` `cli/part_limits::a_limit_without_a_number_is_violated` |
| `[[drives]]` of a library part | `cli/stimulus::lib012_c01_default_without_a_stimulus` | `cli/stimulus::names_of_drives_are_unique_in_the_part` |
| `.board` | `cli/pcb_coils::c7_c12_step_into_the_coil` `cli/pcb_coils::path_counts_from_the_file_with_the_line` `cli/pcb_coils::every_analysis_takes_the_coil` `cli/pcb_coils::project_files_and_kicad_projects` | `cli/pcb_coils::project_files_and_kicad_projects` `cli/pcb_coils::c10_missing_board` `cli/pcb_coils::other_commands_take_or_refuse_the_board` |
| `coil=` of an inductor | `cli/pcb_coils::c7_c12_step_into_the_coil` `cli/pcb_coils::c11_typed_inductance` | `cli/pcb_coils::c8_c9_errors_in_the_netlist` |
| `parasitics=` of `.board` | `cli/board_parasitics::c5_c6_a_load_step_drops_the_voltage_of_its_pad` `cli/board_parasitics::c3_c4_off_changes_nothing` | `cli/board_parasitics::c2_the_words_of_parasitics` `cli/board_parasitics::c11_a_missing_part_leaves_its_net_ideal` |
| `run --cache` with a board | `cli/pcb_coils::stored_results_know_the_board` | `cli/pcb_coils::stored_results_know_the_board` |
| `.stim` | `cli/stimulus::lib012_c04_steps` | `cli/stimulus::malformed_lines_are_refused` |
| `stim` of a reference test | `cli/stimulus::lib012_c29_one_reference_test_per_mode` | `cli/stimulus::stimuli_of_a_reference_test_are_checked` |
| measurement file as reference waveform | `cli/stimulus::lib012_c27_reference_in_another_unit_of_the_quantity` | `cli/stimulus::lib012_c28_reference_of_another_quantity` |
| `generic_motor_ac_3ph` with its signals | `cli/motor_induction::three_phase_transient_against_an_own_integration` `cli/motor_induction::mot231_c18_c23_steady_state_and_power_balance` | `cli/motor_induction::mot231_c20_load_above_the_breakdown_torque` `cli/motor_induction::mot231_c22_one_phase_open` `cli/motor_induction::mot231_c35_locked_rotor` |
| `generic_motor_ac_3ph +delta` | `cli/motor_induction::mot231_c21_delta_at_a_lower_voltage` | `cli/motor_induction::without_delta_the_lower_voltage_is_too_low` |
| `generic_motor_ac_1ph` with its signals | `cli/motor_induction::single_phase_transient_against_an_own_integration` `cli/motor_induction::mot231_c24_symmetrical_two_phase_motor` | `cli/motor_induction::mot231_c26_main_winding_alone_does_not_start` `cli/motor_induction::mot231_c27_turns_ratio_of_zero` |
| `generic_motor_dc` with its signals | `cli/motors::mot014_c11_speed_and_time_constant` `cli/motors::mot014_c09_power_balance` | `cli/motors::mot014_c33_power_balance_detects_a_wrong_loss` `cli/motors::mot014_c04_inertia_of_zero` |
| `generic_motor_dc +brush_drop` | `cli/motors::mot014_c14_brush_drop` `cli/motors::t387_c1_both_pin_currents_are_equal` | `cli/motors::mot014_c10_supply_below_the_brush_drop` |
| `generic_motor_dc +coulomb_friction` | `cli/motors::transient_with_all_features` | `cli/motors::mot014_c15_default_features_change_nothing` |
| `generic_motor_dc +thermal` | `cli/motors::mot014_c16_winding_heats_up` | `cli/motors::mot014_c17_heat_capacity_of_zero` |
| `generic_motor_stepper` with its signals | `cli/motor_stepper::mot232_c28_twenty_full_steps` `cli/motor_stepper::mot232_c29_static_torque` `cli/motor_stepper::power_balance_at_constant_speed` | `cli/motor_stepper::mot232_c36_overload_loses_steps` `cli/motor_stepper::mot232_c31_steps_per_rev_of_zero` |
| `generic_motor_stepper +detent` | `cli/motor_stepper::transient_against_an_own_integration` `cli/motor_stepper::detent_holds_without_current` | `cli/motor_stepper::mot232_c30_default_changes_nothing` |
| `generic_motor_dc` as a generator, `+speed_input` | `cli/generator::gen017_c02_c03_loaded_dc_generator` `cli/generator::gen017_c05_dc_generator_driven_by_a_torque` `cli/generator::t386_c1_given_speed_at_the_start` `cli/generator::t386_c3_ramp_of_the_given_speed` | `cli/generator::gen017_c04_shaft_speed_needs_its_feature` `cli/generator::gen017_c06_shaft_torque_is_clamped` `cli/generator::t386_jump_of_the_given_speed_during_the_run` |
| `generic_motor_bldc_3ph` | `cli/generator::gen017_c08_sine_back_emf` `cli/generator::gen017_c10_bridge_with_a_resistor` | `cli/generator::gen017_c33_all_phases_open` `cli/generator::gen017_c12_unknown_shape` |
| `generic_motor_hub_bldc` | `cli/generator::gen017_c13_steady_speed_at_half_throttle` `cli/generator::braking_follows_the_reference` | `cli/generator::gen017_c32_closure_detects_a_wrong_loss` `cli/generator::gen017_c27_c28_impossible_vehicle` `cli/generator::gen017_c29_bus_open_or_too_low` |
| `generic_motor_hub_bldc`, `regeneration` | `cli/generator::gen017_c15_regenerative_braking_charges_the_battery` | `cli/generator::gen017_c18_without_regeneration` `cli/generator::gen017_c17_full_battery_takes_nothing` |
| `generic_motor_hub_bldc +cruise` | `cli/generator::gen017_c23_c25_drive_cycle` | `cli/generator::gen017_c24_cruise_at_its_limits` |
| `enum` in expressions of a library part | `cli/generator::enum_in_an_expression` | `cli/generator::gen017_c12_unknown_shape` |
| shipped profiles | `cli/stimulus::lib012_c08_day` | `cli/stimulus::lib012_c19_unit_of_a_profile` |
| battery parts, state of charge | `cli/sources::src016_c12_c30_discharge_counts_charge_and_energy` `cli/sources::profile_against_an_own_integration` | `cli/sources::src016_c16_c54_empty_cell_delivers_nothing` `cli/sources::src016_c17_full_cell_takes_no_charge` |
| battery parts, limits | `cli/sources::src016_c15_c20_charge_with_losses` | `cli/sources::src016_c21_too_much_current_without_protection` `cli/sources::src016_c24_undervoltage_from_its_moment_on` |
| battery `+protection` | `cli/sources::src016_c22_protection_opens_and_closes` | `cli/sources::src016_c21_too_much_current_without_protection` |
| battery `+temperature` | `cli/sources::src016_c26_cold_cell` | `cli/sources::temperature_counts_only_with_its_feature` |
| `generic_battery_primary_alkaline` | `cli/sources::src016_c25_alkaline_resistance_rises` | `cli/sources::src016_c23_primary_cell_takes_no_charge` |
| `run --reuse` with library parts | `cli/stimulus::a_changed_file_is_another_result` | `cli/stimulus::reuse_without_a_hidden_column_is_refused` |
| `[reference_layout]` of a library part | `libcheck/reference_layout::c5_a_part_with_a_reference_layout_is_valid` | `libcheck/reference_layout::c6_wrong_values_name_key_and_line` |
| `[fuse]` of a library part | `libcheck/fuse::c1_every_family_is_listed_without_errors` | `libcheck/fuse::c4_every_fixture_gives_its_message` `libcheck/fuse::wrong_tables_are_refused` |
| hint of a reference layout | `layout/reference_layout::c7_c8_hint_that_there_is_a_reference_layout` | `layout/reference_layout::c7_c8_hint_that_there_is_a_reference_layout` |
| roles of a reference layout | `layout/reference_layout::roles_and_their_capacitors` | `layout/reference_layout::roles_and_their_capacitors` |
| `[[hot_loop]]` of the layout config | `layout/reference_layout::c3_input_loop_of_a_converter` `layout/reference_layout::c13_output_loop_of_a_converter` | `layout/reference_layout::c4_c15_pins_on_a_wrong_net_are_findings` `layout/reference_layout::c14_wrong_config_entries` |
| `power_pins`, `caps`, `shared` of `[[decoupling]]` | `layout/reference_layout::c1_one_row_per_pin_of_the_list` `layout/reference_layout::a_shared_list_gives_the_nearest_capacitor` | `layout/reference_layout::c14_wrong_config_entries` |
| `[registers]` of a library part | `cli/power_monitor::c8_energy_and_charge_of_one_second` | `cli/power_monitor::c4_shunt_voltage_beyond_the_range` |
| `[registers.spi]` of a library part | `cli/power_monitor_spi::c3_c4_device_id_over_spi` | `libcheck/registers::errors_of_spi_and_alert` |
| `[registers.i2c]` of a library part | `cli/power_monitor_i2c::c11_acknowledge_and_bytes_of_the_right_address` | `libcheck/registers::errors_of_i2c` |
| `[registers.alert]` of a library part | `cli/power_monitor_spi::alert_falls_at_the_end_of_the_conversion` | `libcheck/registers::errors_of_spi_and_alert` |
| SPI frames of the power monitor | `cli/power_monitor_spi::c5_current_of_the_example` | `cli/power_monitor_spi::c6_frame_cut_after_12_clocks` |
| I²C transfers of the power monitor | `cli/power_monitor_i2c::c6_current_with_shunt_cal` | `cli/power_monitor_i2c::c12_no_acknowledge_for_another_address` |
| I²C address pins | `cli/power_monitor_i2c::address_pins_at_gnd_vs_sda_and_scl` | `cli/power_monitor_i2c::two_monitors_on_one_bus` |
| notice about the I²C timing | `cli/power_monitor_i2c::c13_hold_time_violated` | `cli/power_monitor_i2c::clock_of_1_mhz_needs_fast_plus` |
| I²C clock without corners | `cli/power_monitor_i2c::clocks_without_corners` | `cli/power_monitor_i2c::notice_for_a_clock_that_is_too_fast_to_follow` |
| pin ALERT of the part with I²C | `cli/power_monitor_i2c::c14_c15_alert_of_the_bus_limit` | `cli/power_monitor_i2c::alert_latch_polarity_and_conversion_ready` |
| SPI clock and CS without corners | `cli/spi_clock_sources::t279_c1_frequencies_steps_and_phases` | `cli/spi_clock_sources::t279_c2_notice_for_a_source_that_is_too_fast` |
| notice about the SPI clock | `cli/power_monitor_spi::c7_clock_above_the_maximum` | `cli/power_monitor_spi::the_notice_also_comes_without_rows_with_steps_and_in_tests` |
| pin limits `abs_max_voltage`, `abs_min_voltage`, `abs_max_current` | `cli/part_limits::c8_c9_the_pin_limits_of_the_ldo_are_checked` | `cli/part_limits::the_pin_current_of_the_led_is_checked` |
| trapezoidal method | `core/mms::mms_trapezoid` | `core/invariants::lc_energy_detects_gain` |
| backward Euler method | `core/mms::mms_backward_euler` | `core/invariants::lc_energy_detects_no_decrease` |
| gear method | `cli/gear_pulse::gear_runs_a_pulse_like_the_trapezoidal_method` | `cli/gear_pulse::gear_keeps_the_step_limit_error` |
| adaptive steps | `core/sim::rc_fixed_adaptive_reuse_and_bdf2` | `core/sim::invalid_settings_are_rejected` |
| dense and sparse solver | `core/sparse_lu::sparse_lu_random_matrices_meet_residual_limit` | `core/sparse_lu::singular_matrix_with_default_backend` |
| compiled solver | `core/compiled_parts::led_strands_run_compiled_within_the_limit` | `core/sparse_plan::building_on_bad_input_is_an_error` |
| stepwise run with new values | `core/stepwise::step074_new_values_in_a_switching_circuit` | `core/stepwise::step074_resume_of_another_circuit_fails_with_e0351` |
| live session (JSON-RPC) | `cli/session::step074_c10_example_of_the_docs` `cli/session::step074_c06_progress_comes_every_100_ms` | `cli/session::step074_c11_messages_that_are_no_requests` `cli/session::step074_c09_closed_input_ends_the_process` |
| stepwise run, snapshot | `core/stepwise::step029_c07_restore_reproduces_the_run` | `core/stepwise::step029_c08_snapshot_of_another_circuit_fails_with_e0351` |
| library part in a netlist | `cli/library_parts::lib010_c01_divider` | `cli/library_parts::all_card_errors_in_one_run` |
| reference test of a part | `cli/library_parts::every_stimulus_and_expectation_kind` | `cli/library_parts::every_expectation_kind_detects_a_wrong_value` |
| parts `generic_led`, `generic_led_strip` | `cli/led_lamp_pot::ctl234_c25_self_heating` `cli/led_lamp_pot::ctl234_c27_powers_of_the_strip` `cli/led_lamp_pot::ctl385_c02_nominal_voltage_above_the_knee` | `cli/led_lamp_pot::ctl234_c26_negative_thermal_resistance` `cli/led_lamp_pot::ctl234_c28_dimmer_above_one` `cli/led_lamp_pot::ctl385_c01_nominal_voltage_not_above_the_knee` |
| part `generic_lamp_incandescent` | `cli/led_lamp_pot::ctl234_c30_cold_start` | `cli/led_lamp_pot::ctl234_c31_cold_ratio_out_of_range` |
| part `generic_potentiometer` | `cli/led_lamp_pot::ctl234_c38_audio_tracks` | `cli/led_lamp_pot::ctl234_c40_unknown_taper` |
| part `generic_relay` | `cli/relay_button::ctl015_c15_pull_in_and_drop_out` `cli/relay_button::ctl015_c19_bounce_of_the_relay` | `cli/relay_button::ctl015_c16_between_the_thresholds` `cli/relay_button::ctl015_c18_drop_out_above_pull_in` |
| parts `generic_fuse_*` | `cli/fuse::c3_every_part_blows_inside_its_windows` `cli/fuse::c6_c8_short_circuit_blows_with_a_line_and_opens` `cli/fuse::c7_c10_a_hot_fuse_blows_earlier` | `cli/fuse::c5_c11_rated_current_holds_for_an_hour` `cli/fuse::c11_a_blown_fuse_stays_open` `cli/fuse::c2_c9_wrong_ratings_are_refused` |
| `.stim pwl` with the table of `layout thermal --csv` | `cli/fuse::the_board_temperature_heats_the_fuse` | `cli/fuse::the_board_temperature_heats_the_fuse` |
| part `generic_button_push` | `cli/relay_button::ctl015_c33_button_pressed` | `cli/relay_button::ctl015_c34_button_half_pressed` `cli/relay_button::ctl015_c36_no_bounce_is_no_bounce_count` |
| part `generic_power_supply_lab` | `cli/lab_supply::src235_c04_constant_voltage` `cli/lab_supply::src235_c05_constant_current` | `cli/lab_supply::src235_c06_the_current_never_exceeds_the_limit` `cli/lab_supply::src235_c47_output_resistance_zero` |
| part `generic_solar_panel` | `cli/solar_panel::src236_c31_standard_conditions` `cli/solar_panel::src236_c36_one_dark_substring` | `cli/solar_panel::src236_c34_values_that_do_not_fit_each_other` `cli/solar_panel::src236_c35_no_light_no_power` |
| part `generic_servo_hobby`, pulse and motion | `cli/servo::ctl233_c07_angle_of_the_pulse` `cli/servo::ctl233_c11_travel_time` | `cli/servo::ctl233_c08_short_pulse_is_ignored` `cli/servo::ctl233_c09_supply_too_low` |
| part `generic_servo_hobby`, `angle_start` | `cli/servo::ctl310_c02_start_at_the_end_of_the_range` | `cli/servo::ctl310_c01_start_above_the_range` |
| part `generic_servo_hobby`, load and current | `cli/servo::ctl233_c13_supply_current` `cli/servo::power_balance_of_the_servo` `cli/servo::t388_c2_power_just_enough` | `cli/servo::ctl233_c12_load_above_the_stall_torque` `cli/servo::ctl233_c14_stalled_supply_current` `cli/servo::t388_c1_more_power_at_the_shaft_than_from_the_supply` |
| part `generic_wind_turbine` | `cli/wind::src237_c39_c40_start_from_standstill` `cli/wind::src237_c45_energy_while_the_wind_rises` | `cli/wind::src237_c41_cp_max_above_the_betz_limit` `cli/wind::src237_c42_c57_no_wind` |
| wind turbine `+rectifier` | `cli/wind::energy_balance_while_the_speed_rises` | `cli/wind::src237_c46_rectifier_blocks` |
| wind turbine `+power_limit` | `cli/wind::src237_c43_power_limit` | `cli/wind::src237_c44_no_power_limit` |
| outputs never replace inputs | `cli/outputs::different_files_are_written` | `cli/outputs::an_output_that_is_the_netlist_is_refused` `cli/outputs::two_outputs_in_one_file_are_refused` |
| outputs in a folder, `.fft` in included files | `cli/outputs::runs_of_a_folder_are_written_again` `cli/outputs::spectra_of_included_files_are_counted` | `cli/outputs::a_run_of_a_folder_that_is_an_input_is_refused` `cli/outputs::a_run_of_a_folder_that_is_library_data_is_refused` |
| config with the old default name, inputs of `test`, `robust`, `report` | `cli/outputs::test_robust_and_report_refuse_what_they_read` | `cli/outputs::a_config_with_the_old_name_is_refused` |
| project file | `cli/max_ram::project_file_sets_the_budget_and_the_option_wins` | `cli/max_ram::invalid_project_values_are_usage_errors` |
| UART pins of the co-simulation | `cli/cosim::t154_c1_c2_c3_c6_bit_by_bit_byte_arrives_once` | `cli/cosim::t154_c4_wrong_stop_bit_is_one_notice` |
| pin mode `dac` of the co-simulation | `cli/cosim_pin_modes::c1_c9_dac_drives_the_net` | `cli/cosim_pin_modes::c10_faulty_analog` |
| pin mode `touch` of the co-simulation | `cli/cosim_pin_modes::c3_touch_sends_the_crossings` | `cli/cosim_pin_modes::c4_touch_between_the_thresholds_sends_nothing` |
| analog driver of a circuit | `core/analog_driver::ramp_between_two_voltages` | `core/analog_driver::errors_leave_the_schedule_unchanged` |
| protocol message `analog` | `cosim/pin_modes::c9_c11_analog_and_touch_vectors` | `cosim/pin_modes::faulty_analog_ends_the_session` |
| negative integers of the protocol | `cosim/negative_integers::c1_float_fields_accept_negative_integers` | `cosim/negative_integers::c2_integer_fields_refuse_negative_integers` |
| trace files | `trace/trace_log::c1_three_calls_give_three_complete_records` | `trace/trace_log::c10_unwritable_trace_path_is_reported` |
| secrets in trace files | `trace/trace_log::c4_store_results_keeps_the_full_answer` | `trace/trace_log::c3_secrets_and_home_paths_never_reach_the_file` |
| release archive | `cli/package::c1_c2_c3_c6_archive_contents_checksum_and_run` | `cli/package::c8_dirty_tree_stops_and_writes_nothing` |

## lohuwika-mcp

MCP server of LoHuWiKa#021, spec [docs/api/mcp.md](api/mcp.md).

| Feature | Positive | Negative |
|---|---|---|
| `lohuwika-mcp serve --stdio` | `mcp/mcp_stdio::c1_initialize_and_tools_list` | `mcp/mcp_stdio::c1_json_rpc_errors` |
| `lohuwika-mcp serve --http` | `mcp/mcp_http::c7_c10_correct_token_without_origin_works` | `mcp/mcp_http::c2_other_addresses_are_refused_before_any_socket` |
| MCP HTTP session token | `mcp/mcp_http::c7_c10_correct_token_without_origin_works` | `mcp/mcp_http::c8_missing_or_wrong_token` |
| MCP HTTP Origin check | `mcp/mcp_http::c7_c10_correct_token_without_origin_works` | `mcp/mcp_http::c11_origin_is_refused_even_with_token` |
| MCP request limits | `mcp/http::checks_in_order` | `mcp/http::head_errors` `mcp/mcp_http::too_many_connections` |
| `lohuwika-mcp serve --allow` | `mcp/kicad_fake::c13_edit_tool_runs_with_level_edit` | `mcp/kicad_fake::c13_edit_tool_refused_and_kicad_gets_nothing` `mcp/mcp_stdio::r6_bad_allow_is_a_usage_error` |
| `lohuwika-mcp serve --trace` | `mcp/mcp_stdio::c24_trace_records_the_call` | `mcp/mcp_stdio::c25_no_trace_file_by_default` |
| `lohuwika-mcp serve --state-dir` | `mcp/mcp_stdio::c22_token_files_only_for_the_current_user` | `mcp/mcp_stdio::c22_unwritable_state_folder_refuses_to_start` |
| `lohuwika-mcp serve --kicad-socket` | `mcp/kicad_fake::c3_fork_is_recognised` | `mcp/kicad_fake::kicad_socket_option_wins_over_the_environment` |
| `lohuwika-mcp --version` | `mcp/mcp_stdio::version_json_and_usage` | `mcp/cli::serve_usage_errors` |
| MCP tokens (session, owner) | `mcp/mcp_stdio::r10_new_tokens_per_start_in_the_default_folder` | `mcp/mcp_stdio::c9_c23_tokens_never_printed_logged_or_sent` |
| MCP control channel | `mcp/mcp_stdio::c20_c21_control_channel_accepts_only_the_owner_token` | `mcp/control::only_the_owner_token_is_accepted` `mcp/control::connections_have_a_limit` |
| MCP tool `get_status` | `mcp/kicad_fake::c3_c5_get_status_with_all_peers_fine` | `mcp/kicad_fake::c4_unsupported_kicad_version` |
| MCP tool `kicad_get_version` | `mcp/kicad_fake::c3_get_version_from_fake_kicad` | `mcp/kicad_fake::c18_kicad_closes_during_a_call` `mcp/kicad_fake::c18_no_answer_hits_the_time_limit` |
| MCP tool `lohuwika_version` | `mcp/mcp_stdio::c14_compatible_lohuwika_has_no_problems` `mcp/mcp_stdio::c19_lohuwika_found_in_path` | `mcp/mcp_stdio::c15_incompatible_lohuwika` `mcp/mcp_stdio::c19_wrong_lohuwika_bin_is_named` |
| MCP tools `layout_loops`, `layout_decoupling`, `layout_crossings`, `layout_dc` | `mcp/layout_tools::c1_loops_answer_is_the_cli_json` `mcp/layout_tools::c1_other_tools_answer_as_the_cli` | `mcp/layout_tools::c10_compare_without_baseline` `mcp/layout_tools::c6_no_board_open` |
| MCP tool `layout_config_set` | `mcp/layout_tools::c3_config_set_adds_and_changes_a_loop` | `mcp/layout_tools::c4_config_set_needs_level_edit` `mcp/layout_tools::c4_config_set_refuses_bad_entries_and_changes_nothing` |
| MCP tool arguments | `mcp/kicad_fake::c16_c17_arguments_of_a_tool` | `mcp/tools::invalid_arguments_name_the_argument` |
| KiCad IPC envelope | `mcp/kicad_fake::request_bytes_match_protoc` | `mcp/proto::truncated_and_invalid_data_is_refused` |
| KiCad IPC transport (NNG REQ) | `mcp/nng::request_frame_and_reply` | `mcp/nng::wrong_peer_is_refused` |
| MCP tool `pcb_place_footprint` | `mcp/pcb_edit::c1_place_footprint` `mcp/pcb_edit::c1_place_on_the_back_turned` | `mcp/pcb_edit::c1_unknown_footprint_and_bad_arguments` `mcp/pcb_edit::c16_duplicate_reference` |
| MCP tool `pcb_move_item` | `mcp/pcb_edit::c5_move_reports_before_and_after` `mcp/pcb_edit::c5_move_track_and_via` | `mcp/pcb_edit::c2_move_unknown_uuid` `mcp/pcb_edit::c13_locked_items_are_refused_before_any_write` |
| MCP tool `pcb_add_track` | `mcp/pcb_edit::c3_add_track_and_one_undo` | `mcp/pcb_edit::c15_unknown_net` `mcp/pcb_edit::bad_track_and_via_arguments` |
| MCP tool `pcb_add_via` | `mcp/pcb_edit::c17_edit_session_creates_the_via` | `mcp/pcb_edit::c14_read_session_cannot_edit` `mcp/pcb_edit::c10_kicad_rejects_and_the_commit_is_dropped` |
| MCP tool `pcb_delete_items` | `mcp/pcb_edit::delete_items_and_undo` | `mcp/pcb_edit::c13_locked_items_are_refused_before_any_write` |
| MCP tool `pcb_set_field` | `mcp/pcb_edit::c12_edit_an_unlocked_footprint` | `mcp/pcb_edit::c13_locked_items_are_refused_before_any_write` |
| MCP edit commit (one per call) | `mcp/pcb_edit::c4_one_commit_per_call` | `mcp/pcb_edit::c11_kicad_closes_before_end_commit` `mcp/pcb_edit::c6_failed_call_has_no_commit_id` |
| MCP edit without open board | `mcp/pcb_edit::c17_edit_session_creates_the_via` | `mcp/pcb_edit::no_board_open_and_busy_kicad` `mcp/pcb_edit::board_closed_after_open_gives_the_kicad_text` |
| `lohuwika-mcp serve --confirm` | `mcp/pcb_edit::c7_confirmed_edit_is_applied` | `mcp/pcb_edit::c8_unconfirmed_edit_fails_after_60_s` `mcp/cli::serve_usage_errors` |
| `lohuwika-mcp confirm`, `pending` | `mcp/pcb_edit::c7_confirmed_edit_is_applied` | `mcp/pcb_edit::c9_ai_token_cannot_confirm` `mcp/pcb_edit::confirm_command_errors` |
| MCP tool `sim_run` | `mcp/sim_tools::c1_c3_c6_c12_c14_run_waveform_tests_and_files_unchanged` `mcp/sim_kicad::c1_c6_open_board_is_simulated` | `mcp/sim_tools::c2_floating_node_is_a_failed_run` `mcp/sim_tools::c13_incompatible_lohuwika_starts_no_process` `mcp/sim_tools::c15_read_session_is_refused` |
| MCP tool `sim_status` | `mcp/sim_tools::c8_c9_c10_long_run_running_percent_and_stop` | `mcp/sim_tools::c11_unknown_run_id` |
| MCP tool `sim_read_waveform` | `mcp/sim_tools::c1_c3_c6_c12_c14_run_waveform_tests_and_files_unchanged` | `mcp/sim_tools::c4_c5_waveform_errors` |
| MCP tool `sim_stop` | `mcp/sim_tools::c8_c9_c10_long_run_running_percent_and_stop` | `mcp/sim_tools::c8_c9_c10_long_run_running_percent_and_stop` `mcp/sim_tools::c11_unknown_run_id` |
| MCP tool `sim_run_tests` | `mcp/sim_tools::c1_c3_c6_c12_c14_run_waveform_tests_and_files_unchanged` | `mcp/sim_tools::c7_filter_matching_nothing` |
| KiCad board messages | `mcp/pcb_edit::request_bytes_match_protoc` `mcp/pcb_edit::protoc_items_decode` | `mcp/msg::truncated_message_is_refused` |
| KiCad footprint library (`.kicad_mod`, fp-lib-table) | `mcp/footprint::kicad_mod_becomes_a_footprint_instance` | `mcp/footprint::broken_kicad_mod_is_refused` |
| KiCad fork detection | `mcp/kicad_fake::c3_fork_is_recognised` | `mcp/kicad_fake::fixture_responses_decode` |
| `lohuwika-mcp watch` (LoHuWiKa#026) | `mcp/activity::c3_watch_shows_select_then_move` `mcp/activity::c5_watch_json_three_edits` | `mcp/activity::c4_unchanged_board_prints_nothing` `mcp/activity::c17_kicad_closes_while_watching` `mcp/activity::watch_without_a_server_and_usage_errors` |
| `lohuwika-mcp watch --json` | `mcp/activity::c5_watch_json_three_edits` | `mcp/activity/watch::options` |
| `lohuwika-mcp watch --state-dir`, `--token-file` | `mcp/activity::c3_watch_shows_select_then_move` | `mcp/activity::c21_watch_with_a_wrong_owner_token_is_refused` |
| `lohuwika-mcp watch` stream limit | `mcp/activity::too_many_watchers_are_refused` | `mcp/activity::too_many_watchers_are_refused` |
| `lohuwika-mcp serve --share-activity` | `mcp/activity::c7_with_share_activity_the_ai_reads_events` | `mcp/activity::c8_without_share_activity_the_ai_gets_nothing` |
| `lohuwika-mcp serve --log-activity` | `mcp/activity::c11_log_activity_writes_the_day_file` | `mcp/activity::c12_no_log_without_log_activity` `mcp/activity::c18_read_only_log_folder_warns_and_the_stream_goes_on` |
| MCP tool `activity_subscribe` | `mcp/activity::c7_with_share_activity_the_ai_reads_events` | `mcp/activity::c8_without_share_activity_the_ai_gets_nothing` |
| MCP tool `activity_read` | `mcp/activity::c6_c20_activity_read_over_http_needs_the_token` `mcp/activity::c19_corrupt_line_in_an_old_log_is_skipped_and_the_file_stays` | `mcp/activity::activity_read_argument_errors` `mcp/activity::activity_tools_need_level_read` |
| MCP tool `create_part` | `mcp/create_part::c1_c12_three_files_and_no_errors` `mcp/create_part::a_second_part_leaves_the_first_one_alone` `mcp/create_part::power_states_are_stored` | `mcp/create_part::a_failed_check_writes_nothing` `mcp/create_part::c13_c14_reading_is_not_enough_to_create` `mcp/create_part::wrong_input_is_named` |
| MCP tool `get_part_template` | `mcp/create_part::c9_every_template_is_complete` | `mcp/create_part::c10_unknown_category_lists_the_known_ones` |
| MCP tool `render_schematic_sheet` | `mcp/render::c1_c3_c14_one_image_per_sheet` | `mcp/render::c2_an_unknown_sheet_gives_the_list` |
| MCP tool `render_schematic_all` | `mcp/render::c1_c3_c14_one_image_per_sheet` `mcp/render::sheets_outside_of_the_project_folder` | `mcp/render::c4_c18_a_cut_sheet_is_an_error` |
| MCP tool `render_board_layers` | `mcp/render::c5_only_the_area_is_shown` `mcp/render::c13_the_live_board_is_shown` `mcp/render::c15_the_whole_board_without_an_area` | `mcp/render::c6_c7_c8_c16_wrong_areas_layers_and_sizes` `mcp/render::c12_without_kicad_cli_or_document` |
| MCP tool `render_board_3d` | `mcp/render::c9_c10_3d` | `mcp/render::c9_c10_3d` |
| MCP tool `run_erc`: the project stays as it is (LoHuWiKa#377) | `mcp/kicad_checks::t377_c1_c2_erc_writes_nothing_into_the_project` | `mcp/kicad_checks::t377_c3_a_cut_sheet_is_an_error` |
| activity events from polling | `mcp/activity/poll::select_then_move` `mcp/activity/poll::add_delete_modify_rotate_and_deselect` | `mcp/activity/poll::unchanged_board_gives_no_event` `mcp/activity::busy_kicad_during_a_drag_gives_one_move_at_the_end` |
| activity slow clients (`dropped`) | `mcp/activity/bus::client_reading_in_time_loses_nothing` | `mcp/activity::c16_stalled_client_gets_dropped_500` |
| activity day log | `mcp/activity/log::append_and_read_back` | `mcp/activity/log::corrupt_lines_are_skipped_and_the_file_stays` |
| KiCad poll requests (`GetItems`, `GetSelection`) | `mcp/activity/kicad_pcb::requests_match_protoc` | `mcp/activity/kicad_pcb::broken_answers_are_errors` |
| MCP control stream commands | `mcp/activity::c3_watch_shows_select_then_move` | `mcp/activity::c21_watch_with_a_wrong_owner_token_is_refused` |
| MCP server: Ctrl+C during a tool call | `mcp/sim_kicad::ctrl_c_ends_the_import` `mcp/sim_kicad::ctrl_c_ends_kicad_cli_and_its_children` | `mcp/leftovers::only_running_programs_are_killed` `mcp/leftovers::listed_folders_are_removed_and_no_others` |

## Diagnostic codes

| Code | Positive | Negative |
|---|---|---|
| E0001 | `library/valid/part_minimal` | `library/invalid/E0001_toml_syntax` |
| E0002 | `library/valid/manifest_dependencies` | `library/invalid/E0002_listed_file_missing` |
| E0003 | `library/valid/part_minimal` | `library/invalid/E0003_format_version` |
| E0004 | `library/valid/pins_all_keys` | `library/invalid/E0004_key_not_for_model_kind` `library/invalid/E0004_key_not_for_noise_type` `library/invalid/E0004_unknown_key` |
| E0005 | `library/valid/part_minimal` | `library/invalid/E0005_branch_mode_key` `library/invalid/E0005_missing_key` `library/invalid/E0005_power_nodes` `libcheck/test_checks::c2_an_empty_expect_is_refused` |
| E0006 | `library/valid/parameters_all_types` `libcheck/nested_part_checks::right_values_for_a_nested_part_are_accepted` | `library/invalid/E0006_expression_not_allowed` `library/invalid/E0006_wrong_type` `libcheck/nested_part_checks::c4_wrong_type_in_a_test_element_is_refused` |
| E0007 | `library/valid/parameters_all_types` | `library/invalid/E0007_bad_choice` `library/invalid/E0007_inductor_construction` |
| E0010 | `library/valid/part_minimal` | `library/invalid/E0010_part_id` |
| E0011 | `library/valid/manifest_dependencies` | `library/invalid/E0011_duplicate_id` |
| E0012 | `library/valid/pins_all_keys` | `library/invalid/E0012_invalid_name` |
| E0013 | `library/valid/pins_all_keys` | `library/invalid/E0013_duplicate_name` |
| E0014 | `library/valid/manifest_dependencies` | `library/invalid/E0014_version`, `library/invalid/E0014_prerelease` |
| E0020 | `library/valid/source_standard` | `library/invalid/E0020_source_title` |
| E0021 | `library/valid/source_spice_model` | `library/invalid/E0021_license` `library/invalid/E0021_spice_model_license` |
| E0022 | `library/valid/quality_datasheet` | `library/invalid/E0022_quality_datasheet` `library/invalid/E0022_vendor_verified` |
| E0030 | `library/valid/quantities_prefixes` | `library/invalid/E0030_unknown_unit` |
| E0031 | `library/valid/quantities_prefixes` `libcheck/nested_part_checks::right_values_for_a_nested_part_are_accepted` `libcheck/test_checks::c1_right_units_and_other_probes` | `library/invalid/E0031_unit_mismatch` `libcheck/nested_part_checks::c1_wrong_values_for_a_nested_part_are_refused` `libcheck/test_checks::c1_a_wrong_unit_is_refused` |
| E0032 | `library/valid/quantities_prefixes` | `library/invalid/E0032_malformed_quantity` |
| E0033 | `library/valid/load_modes` `libcheck/test_checks::c3_tests_at_the_limits` | `libcheck/finite::values_must_be_finite` `library/invalid/E0033_bead_zero_frequency` `library/invalid/E0033_inductor_gap_width` `library/invalid/E0033_out_of_range` `library/invalid/E0033_peak_width` `library/invalid/E0033_power_current` `libcheck/test_checks::c3_a_test_that_can_only_fail_is_refused` |
| E0034 | `library/valid/parameters_all_types` `libcheck/test_checks::c3_tests_at_the_limits` | `library/invalid/E0034_min_above_max` `libcheck/test_checks::c3_a_test_that_can_only_fail_is_refused` |
| E0035 | `library/valid/parameters_all_types` | `library/invalid/E0035_tolerance` |
| E0040 | `library/valid/pins_all_keys` | `library/invalid/E0040_power_pin` `library/invalid/E0040_unknown_node` `library/invalid/E0040_unknown_node_in_expression` `libcheck/nested_part_checks::c2_current_of_a_nested_part_is_refused` |
| W0041 | `library/valid/pins_all_keys` | `library/invalid/W0041_unused_pin` |
| E0042 | `library/valid/subcircuit_all_element_types` | `library/invalid/E0042_node_count` `library/invalid/E0042_part_pin_unconnected` `libcheck/nested_part_checks::c3_power_needs_two_different_pins` |
| E0050 | `library/valid/subcircuit_part_instances` | `library/invalid/E0050_not_adjustable` |
| E0060 | `library/valid/features_requires` | `library/invalid/E0060_unknown_feature` |
| E0061 | `library/valid/features_requires` | `library/invalid/E0061_feature_cycle` `libcheck/nested_part_checks::c5_cycle_of_features_is_one_error` |
| E0070 | `library/valid/subcircuit_all_element_types` | `library/invalid/E0070_unknown_element_param` |
| E0071 | `library/valid/subcircuit_all_element_types` | `library/invalid/E0071_missing_element_param` |
| E0072 | `library/valid/subcircuit_all_element_types` | `library/invalid/E0072_transition_without_trigger` `library/invalid/E0072_type_and_part` |
| E0073 | `library/valid/subcircuit_part_instances` | `library/invalid/E0073_unknown_part` |
| E0074 | `library/valid/subcircuit_part_instances` | `library/invalid/E0074_part_contains_itself` |
| E0075 | `library/valid/subcircuit_part_instances` | `library/invalid/E0075_unknown_instance_param` |
| E0080 | `library/valid/expressions_syntax` | `library/invalid/E0080_expression_syntax` `libcheck/finite::numbers_in_expressions_must_be_finite` |
| E0080 | `library/valid/expressions_syntax` `libcheck/braces::braces_stay_where_the_engine_takes_them` | `library/invalid/E0080_expression_syntax` `libcheck/braces::braces_around_an_expression_are_refused` |
| E0081 | `library/valid/expressions_syntax` | `library/invalid/E0081_action_target` `library/invalid/E0081_unknown_name` |
| E0082 | `library/valid/expressions_syntax` | `library/invalid/E0082_rising_outside_on` `library/invalid/E0082_unknown_function` |
| W0083 | `library/valid/quantities_prefixes` | `library/invalid/W0083_suffix_m` |
| E0090 | `library/valid/curves_interpolation` | `library/invalid/E0090_data_file_missing` |
| E0091 | `library/valid/curves_interpolation` | `library/invalid/E0091_malformed_csv` `libcheck/finite::curve_cells_must_be_finite` `libcheck/library_data::c5_a_curve_file_that_is_not_utf8` `libcheck/library_data::c5_a_measurement_file_that_is_not_utf8` |
| E0092 | `library/valid/curves_interpolation` | `library/invalid/E0092_not_increasing` |
| E0093 | `library/valid/curves_interpolation` | `library/invalid/E0093_column_missing` |
| E0094 | `library/valid/curves_interpolation` | `library/invalid/E0094_unknown_curve` |
| E0095 | `library/valid/curves_interpolation` | `library/invalid/E0095_path_outside` |
| W0096 | `libcheck/curve_source::c2_a_file_with_its_source_has_no_warning` | `libcheck/curve_source::c1_a_missing_source_is_a_warning` `libcheck/curve_source::c1_an_empty_source_is_a_warning_at_its_line` |
| E0100 | `library/valid/state_machine_full` | `library/invalid/E0100_peak_state` `library/invalid/E0100_unknown_state` |
| E0101 | `library/valid/state_machine_full` | `library/invalid/E0101_unreachable_state` |
| W0102 | `library/valid/state_machine_full` | `library/invalid/W0102_state_without_way_out` |
| E0103 | `library/valid/load_modes` | `library/invalid/E0103_unknown_branch` |
| W0110 | `library/valid/tests_waveforms` | `library/invalid/W0110_no_tests` |
| E0111 | `library/valid/tests_waveforms` | `library/invalid/E0111_no_tolerance` |
| E0112 | `library/valid/tests_waveforms` `libcheck/test_checks::c3_tests_at_the_limits` | `library/invalid/E0112_at_outside_range` `libcheck/test_checks::c3_a_test_that_can_only_fail_is_refused` |
| E0113 | `library/valid/tests_waveforms` | `library/invalid/E0113_unknown_stimulus` |
| W0120 | `library/valid/manifest_dependencies` | `library/invalid/W0120_pattern_matches_nothing` |
| E0121 | `library/valid/manifest_dependencies` | `library/invalid/E0121_dependency_missing` |
| E0122 | `library/valid/manifest_dependencies` | `library/invalid/E0122_dependency_version` |
| E0123 | `libcheck/ctest::merge_override_result_validates` `cli/library_data::c2_same_data_runs_as_before` | `library/invalid/E0123_merge_conflict` `libcheck/library_data::c1_other_data_is_a_conflict` `cli/library_data::c1_run_in_both_orders` |
| W0124 | `libcheck/ctest::merge_override_result_validates` | `library/invalid/W0124_identical_part` `libcheck/library_data::c2_same_data_is_used_once` |
| W0260 | `cli/stimulus::lib012_c16_clamped_at_the_limit` | `cli/stimulus::lib012_c17_no_warning_inside_the_limits` |
| W0320 | `cli/steady::steady018_c06_auto_finds_the_astable_period` | `cli/steady::steady018_c20_two_edges_are_too_few` |
| W0370 | `cli/period_cache::cache031_c07_a_wrong_entry_is_dropped` | `cli/period_cache::cache031_c03_c08_c09_pwm_is_replayed` |
| W0371 | `cli/period_cache::cache031_c16_no_pattern` | `cli/period_cache::cache031_c03_c08_c09_pwm_is_replayed` |
| W0372 | `cli/period_cache::circuits_without_the_cache` | `cli/period_cache::cache031_c03_c08_c09_pwm_is_replayed` |
| E0125 | `library/valid/manifest_dependencies` | `library/invalid/E0125_invalid_override` |
| E0126 | `library/valid/manifest_dependencies` | `library/invalid/E0126_dependency_cycle` |
| E0200 | `cli/library_parts::lib010_c01_divider` | `cli/library_parts::lib010_c02_unknown_part` |
| E0201 | `cli/generic_targets::opamp_parameter_sets` | `cli/library_parts::lib010_c06_unknown_parameter` |
| E0202 | `cli/generic_targets::opamp_parameter_sets` | `cli/library_parts::lib010_c05_value_out_of_range` |
| E0203 | `cli/library_parts::lib010_c08_feature_esr` | `cli/library_parts::lib010_c09_unknown_feature` |
| E0204 | `cli/library_parts::lib010_c01_divider` | `cli/library_parts::lib010_c03_wrong_node_count` |
| E0205 | `cli/library_parts::lib010_c20_every_simulated_part_passes` | `cli/library_parts::lib010_c12_unknown_element_type` |
| E0206 | `cli/library_parts::library_reference_tests` `libcheck/test_checks::c3_tests_at_the_limits` | `cli/library_parts::capacitor_esr_step_detects_a_wrong_esr` `cli/library_parts::sweep_without_or_with_too_many_points` `libcheck/test_checks::c3_a_test_that_can_only_fail_is_refused` |
| E0207 | `cli/library_parts::library_reference_tests` | `cli/library_parts::lib010_c17_no_library` |
| E0209 | `spice/compiled_parts::library_parts_run_on_the_compiled_solver` | `cli/library_parts::model_the_engine_does_not_support` |
| E0210 | `cli/generic_targets::opamp_parameter_sets` | `cli/library_parts::bad_parameter_values` |
| E0211 | `cli/library_parts::part_in_part` `cli/noise_sources::the_shipped_burst_source_keeps_rate_and_duty` | `cli/library_parts::value_the_engine_rejects` `cli/noise_sources::the_shipped_burst_source_refuses_a_long_edge` |
| E0232 | `cli/noise_sources::lib230_c10_same_seed_same_bytes` | `cli/noise_sources::lib230_c12_seed_is_required` |
| E0234 | `cli/state_machines::lib229_c05_busy_after_an_edge` | `cli/state_machines::lib229_c17_two_states_that_switch_each_other` |
| E0260 | `cli/stimulus::lib012_c06_measurement` | `cli/stimulus::lib012_c22_to_c26_broken_measurements` `libcheck/stimulus_codes::every_fixture_gives_its_message` |
| E0261 | `libformat/measurement::lib012_c21_units_become_si` | `libformat/measurement::lib012_c23_unknown_unit` `libcheck/stimulus_codes::every_fixture_gives_its_message` |
| E0262 | `cli/stimulus::lib012_c06_measurement` | `libformat/measurement::lib012_c24_number_of_fields` `libcheck/stimulus_codes::every_fixture_gives_its_message` |
| E0263 | `cli/stimulus::lib012_c06_measurement` | `libformat/measurement::lib012_c25_finite_numbers_only` `libcheck/stimulus_codes::every_fixture_gives_its_message` |
| E0264 | `cli/stimulus::lib012_c06_measurement` | `cli/stimulus::lib012_c26_missing_files` `cli/stimulus_codes::every_fixture_gives_its_message` |
| E0265 | `cli/stimulus::lib012_c20_wind` | `cli/stimulus::lib012_c19_unit_of_a_profile` `libcheck/stimulus_codes::every_fixture_gives_its_message` |
| E0266 | `cli/stimulus::lib012_c09_random` | `cli/stimulus::lib012_c10_random_without_seed` `libcheck/stimulus_codes::every_fixture_gives_its_message` |
| E0267 | `cli/stimulus::lib012_c03_constant` | `cli/stimulus::lib012_c12_unknown_drive` `libcheck/stimulus_codes::every_fixture_gives_its_message` |
| E0268 | `cli/stimulus::lib012_c07_sine` | `cli/stimulus::lib012_c11_unknown_mode` `libcheck/stimulus_codes::every_fixture_gives_its_message` |
| E0269 | `cli/stimulus::lib012_c04_steps` | `cli/stimulus::lib012_c13_steps_in_wrong_order` `libcheck/stimulus_codes::every_fixture_gives_its_message` |
| E0270 | `cli/stimulus::lib012_c05_ramp` | `cli/stimulus::malformed_lines_are_refused` `libcheck/stimulus_codes::every_fixture_gives_its_message` |
| E0271 | `cli/stimulus::case_parameters_and_subcircuits` | `cli/stimulus::malformed_lines_are_refused` `cli/stimulus_codes::every_fixture_gives_its_message` |
| E0272 | `cli/stimulus::lib012_c30_files_are_only_read` | `cli/stimulus::malformed_lines_are_refused` `cli/stimulus_codes::every_fixture_gives_its_message` |
| E0273 | `libformat/measurement::choice_of_a_column` | `libformat/measurement::header_problems_have_their_own_error` `libcheck/stimulus_codes::every_fixture_gives_its_message` |
| E0260 | `cli/stimulus::lib012_c06_measurement` | `cli/stimulus::lib012_c22_to_c26_broken_measurements` |
| E0261 | `libformat/measurement::lib012_c21_units_become_si` | `libformat/measurement::lib012_c23_unknown_unit` |
| E0262 | `cli/stimulus::lib012_c06_measurement` | `libformat/measurement::lib012_c24_number_of_fields` |
| E0263 | `cli/stimulus::lib012_c06_measurement` | `libformat/measurement::lib012_c25_finite_numbers_only` |
| E0264 | `cli/stimulus::lib012_c06_measurement` | `cli/stimulus::lib012_c26_missing_files` |
| E0265 | `cli/stimulus::lib012_c20_wind` | `cli/stimulus::lib012_c19_unit_of_a_profile` |
| E0266 | `cli/stimulus::lib012_c09_random` | `cli/stimulus::lib012_c10_random_without_seed` |
| E0267 | `cli/stimulus::lib012_c03_constant` | `cli/stimulus::lib012_c12_unknown_drive` |
| E0268 | `cli/stimulus::lib012_c07_sine` | `cli/stimulus::lib012_c11_unknown_mode` |
| E0269 | `cli/stimulus::lib012_c04_steps` | `cli/stimulus::lib012_c13_steps_in_wrong_order` |
| E0270 | `cli/stimulus::lib012_c05_ramp` | `cli/stimulus::malformed_lines_are_refused` |
| E0271 | `cli/stimulus::case_parameters_and_subcircuits` | `cli/stimulus::malformed_lines_are_refused` |
| E0272 | `cli/stimulus::lib012_c30_files_are_only_read` | `cli/stimulus::malformed_lines_are_refused` |
| E0273 | `libformat/measurement::choice_of_a_column` | `libformat/measurement::header_problems_have_their_own_error` |
| E0290 | `cli/fit::fit013_c01_true_values_are_found` | `cli/fit::fit013_c02_c03_unknown_parameter_and_instance` |
| E0291 | `cli/fit::fit013_c11_only_the_product_counts` | `cli/fit::fit013_c16_parameter_that_is_not_adjustable` |
| E0292 | `cli/fit::fit013_c01_true_values_are_found` | `cli/fit::fit013_c04_unknown_column_and_probe` |
| E0293 | `cli/fit::fit013_c17_too_few_points` | `cli/fit::fit013_c17_too_few_points` |
| E0294 | `cli/fit::fit013_c07_truth_outside_of_the_bounds` | `cli/fit::fit013_c18_wrong_bounds` |
| E0295 | `cli/fit::fit013_c09_converged` | `cli/fit::fit013_c10_no_convergence` |
| E0296 | `cli/fit::fit013_c13_c14_file_with_the_values` | `cli/fit::fit013_c13_c14_file_with_the_values` |
| E0297 | `cli/fit::fit013_part_in_a_subcircuit` | `cli/fit::fit013_c20_simulation_fails_at_the_start` |
| E0298 | `cli/fit::fit013_c08_report` | `cli/fit::fit013_c21_report_that_cannot_be_written` |
| E0300 | `cli/fit::fit013_time_and_unit_of_the_measurement` | `cli/fit::fit013_time_and_unit_of_the_measurement` |
| E0301 | `cli/fit::fit013_measurement_from_the_closed_solution` | `cli/fit::fit013_time_and_unit_of_the_measurement` |
| W0290 | `cli/fit::fit013_c12_all_parameters_identifiable` | `cli/fit::fit013_c11_only_the_product_counts` |
| W0291 | `cli/fit::fit013_c09_converged` | `cli/fit::fit013_stop_before_convergence_is_a_warning` |
| E0320 | `cli/steady::steady018_c01_c08_buck_settles` | `cli/steady::steady018_c02_unknown_probe_is_e0320` |
| E0321 | `cli/steady::steady018_c10_slow_drift_needs_a_strict_tolerance` | `cli/steady::steady018_c03_c04_bad_values_are_e0321` |
| E0340 | `cli/progress::prog019_c04_none_and_no_option_write_nothing` | `cli/progress::prog019_c02_unknown_mode_is_e0340` |
| E0341 | `cli/progress::prog019_c05_c06_lines_never_go_back` | `cli/progress::prog019_c03_interval_must_be_positive` |
| E0350 | `core/stepwise::step029_same_time_is_a_no_op` | `core/stepwise::step029_c06_backwards_fails_with_e0350_state_unchanged` |
| E0351 | `core/stepwise::step029_c07_restore_reproduces_the_run` | `core/stepwise::step029_c08_snapshot_of_another_circuit_fails_with_e0351` |
| E0352 | `core/stepwise::step029_run_equals_one_piece` | `core/stepwise::step029_c02_methods_before_start_fail_with_e0352` |
| E0353 | `core/stepwise::step029_run_equals_one_piece` | `core/stepwise::step029_c14_failure_mid_run_gives_e0353_and_restore_works` |
| E0354 | `core/stepwise::step029_run_equals_one_piece` | `core/stepwise::step029_e0354_target_after_stop_or_nan` |
| E0355 | `core/pin_drive::pwm_equals_single_edges_bit_for_bit` | `core/pin_drive::drive_errors_leave_the_schedule_unchanged` |
| E0360 | `cli/shooting::shoot030_c01_buck_converges` | `cli/shooting::shoot030_c04_one_iteration_is_too_few` |
| E0361 | `cli/shooting_auto::shoot173_c01_buck_converges` | `cli/shooting_auto::shoot173_c02_auto_needs_a_probe` |
| E0362 | `cli/shooting::shoot030_c01_buck_converges` | `cli/shooting::shoot030_c02_period_zero_is_e0362` `cli/shooting::shoot030_c09_api_with_period_zero` |
| E0363 | `cli/shooting::shoot030_c05_dc_needs_one_iteration` | `cli/shooting::shoot030_c07_growing_is_e0363` `cli/shooting::states_that_can_have_any_value_are_e0363` |
| E0364 | `cli/shooting_auto::shoot173_c05_the_period_is_told_first` | `cli/shooting_auto::shoot173_c04_no_edges_is_e0364` |
| E0365 | `cli/shooting::circuits_with_memory_match_the_settled_run` | `cli/shooting::parts_with_other_memory_are_e0365` |
| E0366 | `cli/shooting::a_later_load_step_gives_a_notice` | `cli/shooting::a_source_with_another_period_is_e0366` |
| E0367 | `cli/shooting::a_run_of_one_period_is_enough` | `cli/shooting::a_period_longer_than_the_run_is_e0367` |
| E0368 | `cli/shooting_auto::a_free_running_circuit_needs_a_larger_tolerance` | `cli/shooting_auto::a_solution_that_stands_still_is_e0368` |
| E0370 | `cli/period_cache::cache031_c03_c08_c09_pwm_is_replayed` | `cli/period_cache::cache031_c04_needs_steady` `cli/period_cache::settings_without_a_pattern_or_out_of_range` |
| E0371 | `cli/period_cache::cache031_c05_q_is_1_3_or_10` | `cli/period_cache::cache031_c05_q_is_1_3_or_10` |
| E0372 | `cli/period_cache::cache031_c06_guard_is_a_share` | `cli/period_cache::cache031_c06_guard_is_a_share` |
| E0356 | `core/pin_drive::pwm_equals_single_edges_bit_for_bit` | `core/pin_drive::drive_errors_leave_the_schedule_unchanged` |
| E0357 | `core/pin_drive::pwm_equals_single_edges_bit_for_bit` | `core/pin_drive::drive_errors_leave_the_schedule_unchanged` |
| E0358 | `cli/power_monitor::c3_c5_c9_registers_of_the_part` | `cli/power_monitor::unknown_monitor_and_not_started` |
| E0500 | `cli/charge::c3_ddt_in_part` | `cli/charge::c4_ddt_in_a_netlist_is_e0500` |
| E0501 | `libcheck/charge::c2_charge_with_q_is_valid` | `libcheck/charge::c2_charge_without_q_is_e0501` `libcheck/charge::every_fixture_gives_its_message` `cli/charge::run_with_a_charge_without_q_is_e0501` |
| E0920 | `cli/fuse::c3_every_part_blows_inside_its_windows` | `cli/fuse::c2_c9_wrong_ratings_are_refused` `libcheck/fuse::c4_every_fixture_gives_its_message` |
| E0921 | `libcheck/fuse::c1_every_family_is_listed_without_errors` | `libcheck/fuse::c4_every_fixture_gives_its_message` `libcheck/fuse::c14_contradicting_points_are_refused` |
| E0922 | `cli/fuse::c3_every_part_blows_inside_its_windows` | `cli/fuse::c2_c9_wrong_ratings_are_refused` `libcheck/fuse::c4_every_fixture_gives_its_message` |
| E0510 | `cli/temperature::c1_line_and_option` | `cli/temperature::c2_below_absolute_zero` |
| E0511 | `cli/temperature::c1_line_and_option` | `cli/temperature::c3_two_lines` |
| E0520 | `cli/pin_current::same_as_zero_volt_source` | `cli/pin_current::c2_c3_unknown_instances_and_pins_are_errors` |
| E0521 | `cli/pin_current::c4_c5_c9_measurements_and_checks_of_a_nested_pin` | `cli/pin_current::c2_c3_unknown_instances_and_pins_are_errors` |
| E0522 | `cli/pin_current::nested_parts_and_joined_nets_equal_the_source` | `cli/pin_current::a_pin_joined_inside_the_part_has_no_current` |
| E0530 | `cli/measure::every_function_takes_an_expression` | `cli/measure::division_by_zero_is_e0530` |
| E0540 | `cli/vdmos::full_model_runs` | `cli/vdmos::wrong_models_are_refused` |
| E0541 | `cli/vdmos::full_model_runs` | `cli/vdmos::wrong_models_are_refused` |
| E0545 | `cli/diode_nbv::c1_knee_equals_ngspice` `cli/diode_nbv::c6_part_equals_netlist_model` | `cli/diode_nbv::c5_nbv_not_above_zero_is_e0545` `cli/diode_nbv::c5_part_with_nbv_zero_is_e0545` |
| E0700 | `layout/info::c1_counts_equal_the_hand_counts` | `layout/info::c11_missing_board_file` |
| E0701 | `layout/info::c3_unknown_tokens_are_skipped` | `layout/info::c2_kicad6_board_is_rejected` |
| E0702 | `layout/config_baseline::route_section_is_left_to_lohuwika_route` | `layout/config_baseline::c5_unknown_key_names_file_and_line` |
| E0703 | `layout/config_baseline::c4_group_limits_the_entries` | `layout/config_baseline::c6_unknown_names` |
| E0704 | `layout/config_baseline::c9_baseline_compare_after_moving_a_footprint` | `layout/config_baseline::c10_compare_without_baseline` |
| E0705 | `layout/config_baseline::c4_default_config_next_to_the_board` | `layout/config_baseline::invalid_config_values` |
| E0706 | `layout/dc::loss_file_and_png` | `layout/dc::png_and_loss_out_need_the_dc_tool` |
| E0707 | `layout/config_baseline::c9_baseline_compare_after_moving_a_footprint` | `layout/config_baseline::broken_baseline_is_an_input_error` |
| E0708 | `layout/config_baseline::c9_group_baseline_has_its_own_file` | `layout/config_baseline::baseline_that_cannot_be_written_is_e0708` |
| E0709 | `layout/config_baseline::baseline_without_a_board_name` | `layout/config_baseline::ctl306_c02_c03_c04_baseline_of_another_board` |
| E0710 | `layout/loops::c1_c3_c5_square_with_four_tracks` | `layout/loops::c12_wrong_entries` |
| E0711 | `layout/loops::c9_slope_of_the_current_from_a_simulation` | `layout/loops::c10_missing_signal_and_broken_result_file` |
| E0712 | `layout/loops::c9_slope_of_the_current_from_a_simulation` | `layout/loops::c10_missing_signal_and_broken_result_file` `layout/loops::ctl307_c03_result_file_without_a_slope` `layout/stray::ctl307_c03_result_file_without_a_slope` |
| E0720 | `layout/decoupling::c1_c3_c13_a_close_capacitor_is_good` | `layout/decoupling::c8_c10_wrong_entries` |
| E0721 | `layout/decoupling::c4_assigned_entries_are_saved_in_the_config` | `layout/decoupling::c5_bad_assign_values` |
| E0730 | `layout/crossings::c7_c8_width_from_the_current` | `layout/crossings::c7_c8_width_from_the_current` |
| E0800 | `cli/comm_cmd::c7_violations_are_listed_and_the_exit_code_stays` | `cli/comm_cmd::c8_strict_ends_with_e0800` |
| E0801 | `cli/comm::c5_override_with_reason_and_notice` | `cli/comm::c6_wrong_overrides` |
| E0802 | `cli/comm::c1_rate_inside_the_limit` | `cli/comm::c10_unknown_protocol_or_mode` |
| E0803 | `core/comm::violations_have_time_link_and_value_and_restore_removes_them` | `core/comm::wrong_rates_and_calls_are_errors_and_keep_nothing` |
| E0740 | `layout/kelvin::c11_the_sense_pads_of_a_4_terminal_shunt_are_the_taps` | `layout/kelvin::c17_c18_c23_wrong_entries` |
| E0741 | `layout/kelvin::c1_c4_c6_c9_a_good_connection_has_no_finding` | `layout/kelvin::c17_c18_c23_wrong_entries` |
| E0742 | `layout/kelvin_dc::c1_a_good_tap_measures_the_shunt` | `layout/kelvin_dc::c10_c11_missing_dc_items` |
| E0743 | `layout/kelvin_dc::c1_a_good_tap_measures_the_shunt` | `layout/kelvin_dc::c10_c11_missing_dc_items` |
| E0900 | `layout/dc::c3_current_is_conserved` | `layout/dc::c8_source_without_sink_is_e0900` |
| E0901 | `layout/dc::c1_strip_resistance_equals_rho_l_over_wt` | `layout/dc::c9_too_fine_grid_is_e0901` |
| E0902 | `layout/dc::c3_current_is_conserved` | `layout/dc::e0902_solver_limit` |
| E0903 | `layout/dc::area_source_resistive_sink_and_element` | `layout/dc::e0903_setup_errors` |
| E0904 | `layout/dc::loss_file_and_png` | `layout/dc::loss_file_that_cannot_be_written_is_e0904` |
| E0910 | `layout/thermal::c4_hot_copper_evens_the_currents` | `layout/thermal::e0910_when_current_and_temperature_do_not_fit` |
| E0911 | `layout/thermal::c4_hot_copper_evens_the_currents` | `layout/thermal::c8_too_much_current_stops_with_e0911_and_keeps_the_csv` |
| E0912 | `layout/thermal::c5_without_tempco_the_currents_stay` | `layout/thermal::c9_dt_must_be_above_zero` |
| E0940 | `layout/field::ref_net_option_wins_over_the_config` | `layout/field::c10_unknown_reference_net_is_e0940` |
| E0941 | `layout/field::ref_net_option_wins_over_the_config` | `layout/field::reference_net_sets_zero_and_unsolved_net_is_e0941` |
| E0942 | `layout/field::png_dir_holds_one_image_per_layer` | `layout/field::png_dir_that_cannot_be_created_is_e0942` |
| E0943 | `layout/emc::c3_near_field_above_a_straight_track_equals_biot_savart` | `layout/emc::c9_near_field_height_must_be_above_the_copper` |
| E0944 | `layout/emc::default_list_and_views_of_r1` | `layout/emc::c8_empty_frequency_list_is_e0944_and_writes_nothing` |
| E0950 | `layout/hf::c9_c15_same_input_same_output_without_warnings` | `layout/hf::c7_too_fine_grid_stops_before_the_matrix` |
| E0951 | `layout/hf::c14_log_list_gives_one_result_per_point` | `layout/hf::c10_negative_frequency_is_e0951` |
| E0952 | `layout/hf::c14_log_list_gives_one_result_per_point` | `layout/hf::unreadable_frequency_lists_are_e0952` |
| E0960 | `layout/dc_ipc::c1_c2_c10_current_and_width_of_a_straight_track` | `layout/dc_ipc::c7_delta_t_out_of_range_is_e0960` |
| E1000 | `cli/measure::differential_voltage_source_current_and_alias` | `cli/measure::c2_unknown_signal_is_e1000_before_the_run` |
| E1001 | `cli/measure::c1_c3_c5_c9_measurements_of_the_rc_step` | `cli/measure::c10_failed_check_exits_3_with_e1001_last` |
| E1002 | `cli/measure::rms_pp_min_and_fall_cross_edges` | `cli/measure::syntax_errors_are_e1002` |
| E1003 | `cli/measure::rms_pp_min_and_fall_cross_edges` | `cli/measure::c13_duplicate_measurement_names_both_lines` |
| E1004 | `cli/measure::c1_c3_c5_c9_measurements_of_the_rc_step` | `cli/measure::c12_check_of_an_unknown_measurement` |
| E1005 | `cli/fft::c1_a_second_harmonic_of_one_percent` | `cli/fft::a_fundamental_outside_the_spectrum` |
| E1010 | `cli/report::c1_passing_run_json_validates` | `cli/report::c7_unknown_format_is_e1010` |
| E1011 | `cli/report::c3_passing_run_junit` | `cli/report::c8_unwritable_report_is_e1011_and_csv_is_complete` |
| E1012 | `cli/test_cmd::c3_runs_all_tests_in_file_order` | `cli/test_cmd::c19_netlist_error_in_every_test` |
| E1013 | `cli/max_steps::r1_exact_limit_is_enough` | `cli/max_steps::r2_limit_reached_in_report_as_e1013` |
| E1014 | `cli/report::c6_both_formats_agree` | `cli/report::c11_same_path_twice_is_e1014_and_nothing_written` |
| E1015 | `cli/html_report::c10_currents_have_the_unit_ampere` | `cli/html_report::c7_an_unknown_signal_is_e1015` |
| E1020 | `cli/cosim::c01_handshake_and_run` | `cli/cosim::c10_c11_bye_and_unreachable_endpoint` |
| E1021 | `cli/cosim::c01_handshake_and_run` | `cli/cosim::c12_no_common_version` |
| E1022 | `cli/cosim::t144_c1_run_ends_at_the_stop_time` | `cli/cosim::c13_c20_timeout` |
| E1023 | `cli/cosim::t144_c1_run_ends_at_the_stop_time` | `cli/cosim::c14_endpoint_bye_with_code` |
| E1024 | `cli/cosim::c03_c09_edge_drives_the_pin` | `cli/cosim::c15_pin_and_net_errors` |
| E1025 | `cli/cosim::c03_c09_edge_drives_the_pin` | `cli/cosim::c15_pin_and_net_errors` |
| E1026 | `cli/cosim::c03_c09_edge_drives_the_pin` | `cli/cosim::c15_pin_and_net_errors` |
| E1027 | `cli/cosim::t146_c2_all_events_are_in_the_file` | `cli/cosim::c02_config_without_address` |
| E1028 | `cli/cosim::t144_c2_event_at_the_last_ps` | `cli/cosim::endpoint_protocol_error_is_answered_with_bye` |
| E1029 | `cli/cosim::t148_c1_sample_after_an_edge_of_another_endpoint` | `cli/cosim::adc_sample_gets_the_node_voltage` |
| E1030 | `cli/fft::c1_a_second_harmonic_of_one_percent` | `cli/fft::c5_too_few_samples` |
| E1031 | `cli/fft::c2_a_pure_sine` | `cli/fft::c6_noise_has_no_fundamental` |
| E1032 | `cli/fft::c4_the_spectrum_as_a_file` | `cli/fft::c10_a_file_without_a_spectrum` |
| E1040 | `cli/op::c1_divider` | `cli/op::c7_no_convergence_is_e1040` |
| E1041 | `cli/dc_sweep::c4_c10_schmitt_trigger_keeps_its_state` | `cli/dc_sweep::c6_a_point_without_solution_ends_the_sweep` |
| E1042 | `cli/dc_sweep::c3_nested_sweep_of_two_sources` | `cli/dc_sweep::c7_too_many_points` |
| E1043 | `cli/dc_sweep::c12_parameter` | `cli/dc_sweep::c8_unknown_source_or_parameter` |
| E1050 | `cli/step::list_and_decade_steps` | `spice/netlist/step::no_step_and_bad_steps` |
| `.step dec` with very many points | `spice/netlist/step::t368_values_keep_their_bits` `spice/netlist/step::t368_tiny_range_ends` | `spice/netlist/step::t368_very_many_points_are_refused_at_once` |
| E1051 | `cli/step::linear_step_gives_one_run_per_value` | `cli/step::step_errors` |
| E1052 | `cli/step::jobs_do_not_change_the_output` | `cli/step::step_errors` |
| E1053 | `cli/step::linear_step_gives_one_run_per_value` | `cli/step::step_without_tran_fails` |
| E1060 | `cli/tolerance::monte_carlo_divider` | `cli/tolerance::tolerance_errors` |
| E1061 | `cli/tolerance::monte_carlo_divider` | `cli/tolerance::tolerance_errors` |
| E1062 | `cli/tolerance::monte_carlo_divider` | `cli/tolerance::library_parts_are_not_toleranced` |
| E1063 | `cli/tolerance::zero_tolerance_keeps_the_value` | `cli/tolerance::tolerance_errors` |
| E1064 | `cli/tolerance::worst_case_sensitivity` | `cli/tolerance::worst_case_sensitivity` |
| E1065 | `cli/tolerance::t336_c1_part_parameter_in_monte_carlo` | `cli/tolerance::t336_c2_wrong_part_targets` |
| E1066 | `cli/tolerance::t336_c6_parameters_without_tolerance` | `cli/tolerance::t336_c6_parameters_without_tolerance` `cli/project_sidecar::t336_c4_device_parameters_without_tolerance` |
| E1067 | `cli/tolerance::t336_c6_parameters_without_tolerance` | `cli/tolerance::t336_c6_parameters_without_tolerance` `cli/project_sidecar::t336_c4_device_parameters_without_tolerance` |
| E1068 | `cli/tolerance::t336_c5_drawn_value_written_by_hand` | `cli/tolerance::t336_c2_wrong_part_targets` |
| E1069 | `spice/netlist/tolerance::gauss_draws_stay_inside_the_limits` | `cli/tolerance::t336_c2_wrong_part_targets` |
| E1070 | `cli/max_ram::a_large_budget_keeps_the_results_in_ram` | `cli/max_ram::invalid_sizes_give_e1070` |
| E1071 | `cli/record_checks::c1_only_time_and_the_measured_signals` | `cli/record_checks::c2_c9_checks_without_a_measurement_is_e1071` |
| E1072 | `cli/record_checks::c3_window_cuts_rows_not_measurements` | `cli/record_checks::c4_bad_windows_are_e1072` |
| E1073 | `cli/record_none::c1_every_measurement_netlist_gives_the_same_bits` | `cli/record_none::c3_duty_needs_the_whole_run_e1073` |
| E1075 | `cli/record_on_fail::c1_c7_only_rows_of_failed_runs` | `cli/record_on_fail::c4_c6_errors` |
| E1076 | `cli/record_on_fail::c2_c7_rows_around_the_failure` | `cli/record_on_fail::c4_c6_errors` |
| E1074 | `cli/record_none::record_all_is_the_default_byte_for_byte` | `cli/record_none::c4_record_none_with_output_is_e1074_and_writes_no_file` |
| E1080 | `cli/calc_cli::c6_values_with_suffix` | `cli/calc_cli::c8_c11_values_must_be_positive` |
| E1081 | `cli/calc_cli::c2_divider_takes_the_best_pair_of_the_series` | `cli/calc_cli::c9_c10_voltages_in_the_wrong_order` |
| E1082 | `cli/calc_cli::c4_led_takes_the_next_series_value_up` | `cli/calc_cli::c9_c10_voltages_in_the_wrong_order` |
| E1090 | `cli/ratings::c2_c12_no_violation_is_one_line` | `cli/ratings::c3_strict_gives_exit_3_and_e1090` |
| E1091 | `cli/ratings::c11_exactly_the_limit_is_no_violation` | `cli/ratings::c9_a_limit_that_is_not_positive_is_e1091` |
| E1100 | `cli/import_asc::c4_symbol_file_next_to_the_schematic` | `cli/import_asc::c5_symbol_without_pin_data` |
| E1101 | `cli/import_asc::c9_c14_c15_text_encodings` | `cli/import_asc::c9_c14_c15_text_encodings` |
| E1102 | `cli/import_asc::c1_c6_c7_c13_rc_low_pass_runs` | `cli/import_asc::c10_c11_files_that_are_no_schematic` |
| E1103 | `cli/import_asc::c2_resistor_in_eight_orientations` | `cli/import_asc::c10_c11_files_that_are_no_schematic` |
| E1104 | `cli/import_asc::c1_c6_c7_c13_rc_low_pass_runs` | `cli/import_asc::c10_c11_files_that_are_no_schematic` |
| E1105 | `cli/import_asc::c4_symbol_file_next_to_the_schematic` | `cli/import_asc::wrong_symbol_files` |
| E1106 | `cli/import_asc::c1_c6_c7_c13_rc_low_pass_runs` | `cli/import_asc::c10_c11_files_that_are_no_schematic` |
| E1110 | `cli/session::step074_c02_same_values_as_a_run` | `cli/session::step074_c07_nothing_works_without_a_netlist` |
| E1111 | `cli/session::step074_c03_new_resistor_counts_at_once` | `cli/session::step074_c08_unknown_parameters` |
| E1112 | `cli/session::step074_c03_source` | `cli/session::step074_c04_zero_ohm_is_refused` |
| E1113 | `cli/session::step074_c05_restore_gives_the_same_again` | `cli/session::step074_c12_other_errors` |
| E1114 | `cli/session::step074_c02_same_values_as_a_run` | `cli/session::step074_c12_other_errors` |
| E1115 | `cli/session::step074_library_parts` | `cli/session::step074_load_errors_leave_no_netlist` |
| E1120 | `cli/laplace::c1_c2_c16_first_order_low_pass` | `cli/laplace::c4_c6_c9_c10_c12_c17_refused_expressions` |
| E1121 | `cli/laplace::numerator_of_full_degree_and_two_sources` | `cli/laplace::c4_c6_c9_c10_c12_c17_refused_expressions` |
| E1122 | `cli/laplace::c3_second_order_overshoot` | `cli/laplace::c4_c6_c9_c10_c12_c17_refused_expressions` |
| E1123 | `cli/laplace::c15_order_20` | `cli/laplace::c4_c6_c9_c10_c12_c17_refused_expressions` |
| E1124 | `cli/laplace::c15_order_20` | `cli/laplace::c4_c6_c9_c10_c12_c17_refused_expressions` |
| E1130 | `cli/fit::orders_beside_the_true_one` | `cli/fit::c8_c9_wrong_data` |
| E1131 | `cli/fit::c1_c2_poles_of_a_known_function` | `cli/fit::c8_c9_wrong_data` |
| E1132 | `cli/fit::c1_c2_poles_of_a_known_function` | `cli/fit::c8_c9_wrong_data` |
| E1133 | `cli/fit::c4_c5_model_beside_the_circuit_in_a_transient` | `cli/fit::output_equal_to_the_input_is_refused` |
| E1140 | `layout/prima::c1_twenty_states_of_two_ports_within_half_a_db` | `layout/prima::c2_order_of_the_network_size_is_e1140` |
| E1141 | `layout/prima::c1_twenty_states_of_two_ports_within_half_a_db` | `layout/prima::c7_unknown_port_is_e1141` |
| E1142 | `layout/prima::reduced_model_keeps_dc_and_converges_to_the_network` | `layout/prima::reduction_failures_are_e1142` |
| E1143 | `layout/prima::c1_full_network_equals_hf` | `layout/prima::wrong_port_lists_are_e1143` |
| E1144 | `layout/prima::c3_reduced_model_has_no_negative_real_part` | `layout/prima::c4_negative_resistor_is_rejected_with_its_frequency` |
| E1145 | `layout/prima::same_input_same_model` | `layout/prima::unwritable_model_is_e1145` |
| E1150 | `cli/harmonic_balance::c2_clipper_equals_a_long_transient` | `cli/harmonic_balance::c6_hard_switching` |
| E1151 | `cli/harmonic_balance::c7_number_of_harmonics` | `cli/harmonic_balance::c7_number_of_harmonics` |
| E1152 | `cli/harmonic_balance::c1_low_pass` | `cli/harmonic_balance::c8_sources_that_are_no_harmonic` |
| E1153 | `cli/harmonic_balance::sources_without_a_period` | `cli/harmonic_balance::sources_without_a_period` |
| E1154 | `cli/harmonic_balance::a_part_with_a_memory_is_refused` | `cli/harmonic_balance::a_part_with_a_memory_is_refused` |
| E1155 | `cli/harmonic_balance::direct_voltages_that_are_free` | `cli/harmonic_balance::a_resonance_without_losses` |
| E1156 | `cli/harmonic_balance::c7_number_of_harmonics` | `cli/harmonic_balance::too_many_harmonics_for_the_memory` |
| E1157 | `cli/harmonic_balance::a_solution_the_circuit_leaves_is_no_result` | `cli/harmonic_balance::a_solution_the_circuit_leaves_is_no_result` |
| E1160 | `cli/ac_analysis::sweeps_and_source_values` | `cli/ac_analysis::c7_no_source_with_a_magnitude` |
| E1161 | `cli/ac_analysis::c3_common_source` | `cli/ac_cmd::c8_a_device_without_a_model_is_named` `cli/ac_analysis::a_vertical_slope_is_refused` |
| E1162 | `cli/ac_analysis::c4_series_resonance` | `cli/ac_cmd::c9_a_singular_frequency_ends_the_table` |
| E1163 | `cli/ac_analysis::c5_real_and_imaginary_part` | `cli/ac_analysis::c11_unknown_format` |
| E1170 | `cli/noise_analysis::c1_c8_thermal_noise_of_a_resistor` | `cli/noise_analysis::c5_c9_input_and_first_frequency` |
| E1171 | `cli/noise_analysis::c1_c8_thermal_noise_of_a_resistor` | `cli/noise_analysis::c5_c9_input_and_first_frequency` |
| E1180 | `cli/pole_zero::ladders` | `cli/pole_zero::c5_too_many_nodes` |
| E1181 | `cli/pole_zero::c1_low_pass` | `cli/pole_zero::c7_unknown_node` |
| E1182 | `cli/pole_zero::unstable_circuit_and_transfer_function` | `cli/pole_zero::no_list_no_solution_no_influence` |
| E1183 | `cli/pole_zero::no_list_no_solution_no_influence` | `cli/pole_zero::no_list_no_solution_no_influence` |
| E1184 | `cli/pole_zero::c1_low_pass` | `cli/pole_zero::no_list_no_solution_no_influence` |
| E1300 | `cli/pdf_report::c3_config_checks_choose_by_pattern` | `cli/pdf_report::c4_pattern_without_match_gives_e1300` |
| E1301 | `cli/pdf_report::c1_failed_check_is_shown_as_fail` | `cli/pdf_report::c2_unwritable_output_gives_e1301_and_no_file` |
| E1302 | `cli/pdf_report::c6_run_and_layout_sources_on_the_title_page` | `cli/pdf_report::c7_project_without_results_gives_e1302` |
| E1303 | `cli/test_cmd::c4_folder_with_one_project_file` | `cli/pdf_report::folder_with_two_project_files_gives_e1303` |
| E1304 | `cli/test_cmd::c8_all_keys_parse` | `cli/pdf_report::project_file_and_its_errors` |
| E1305 | `cli/pdf_report::c6_run_and_layout_sources_on_the_title_page` | `cli/pdf_report::project_file_and_its_errors` |
| E1306 | `cli/pdf_report::c5_exclude_wins_with_a_notice` | `cli/pdf_report::exclude_of_every_check_gives_e1306` |
| E1307 | `cli/pdf_report::c11_same_input_gives_identical_bytes` | `cli/pdf_report::project_file_and_its_errors` |
| E1310 | `cli/robust::rc_example_runs` | `cli/robust::c5_netlist_without_check_is_e1310` |
| E1311 | `cli/robust::c13_baseline_is_the_first_row` | `cli/robust::c6_failing_baseline_is_e1311` |
| E1312 | `cli/robust::parts_limits_the_faults` | `cli/robust::c4_unknown_part_is_e1312` |
| E1313 | `cli/robust::c2_drift_of_5_percent_breaks_nothing` | `cli/robust::c3_drift_out_of_range_is_e1313` |
| E1314 | `cli/robust::c10_json_is_the_same_for_1_and_8_threads` | `cli/robust::c11_zero_threads_is_e1314` |
| E1315 | `cli/robust::c1_open_and_short_of_both_resistors_break_the_check` | `cli/robust::unknown_fault_and_usage_errors` |
| E1316 | `cli/robust::t300_c3_tran_netlist_keeps_its_report` | `cli/robust::t300_c1_c2_other_analyses_are_e1316` |
| E1320 | `layout/reference_layout::c1_one_row_per_pin_of_the_list` | `layout/reference_layout::c2_a_listed_pin_that_is_not_on_the_board_is_e1320` |
| E1321 | `layout/reference_layout::c9_c10_a_capacitor_away_from_its_reference_position` | `layout/reference_layout::reference_without_a_usable_part` |
| E1325 | `mcp/layout_apply::c1_c2_c6_both_capacitors_go_to_their_places` | `mcp/layout_apply::c8_unsaved_changes` |
| E1326 | `mcp/layout_apply::c1_c2_c6_both_capacitors_go_to_their_places` | `mcp/layout_apply::c3_no_backup_no_change` |
| E1327 | `mcp/layout_apply::c1_c2_c6_both_capacitors_go_to_their_places` | `mcp/layout_apply::e1327_the_board_is_not_open` |
| E1328 | `mcp/layout_apply::c1_c2_c6_both_capacitors_go_to_their_places` | `mcp/layout_apply::e1328_kicad_refuses` |
| E1330 | `layout/mech::cutout_and_arc_outline_are_read` | `layout/mech::c11_open_outline_is_e1330` |
| E1331 | `layout/mech::json_has_the_documented_fields` | `layout/mech::modes_out_of_range_is_e1331` |
| E1332 | `layout/mech::c5_fixed_holes_give_a_higher_first_frequency_than_pinned` | `layout/mech::c6_hole_not_on_the_board_is_e1332` |
| E1333 | `cli/mech_cli::c9_json_matches_the_schema_and_one_png_per_mode` | `cli/mech_cli::c14_image_that_cannot_be_written_is_e1333_and_no_json` |
| E1334 | `layout/mech::c5_fixed_holes_give_a_higher_first_frequency_than_pinned` | `layout/mech::invalid_config_is_e1334` `layout/mech::config_that_cannot_be_read_is_e1334` |
| E1335 | `layout/mech::c4_halving_the_element_size_changes_f1_below_one_percent` | `layout/mech::mesh_limits_are_e1335` |
| E1336 | `layout/mech::c1_simply_supported_rectangle_matches_navier` | `layout/mech::stiffness_out_of_range_is_e1336` |
| E1340 | `cli/interference::mains_harmonics_give_expected_thd` | `cli/interference::mains_harmonics_above_100_percent_is_e1340` |
| E1341 | `cli/interference::telegraph_with_1000_toggles_runs` | `cli/interference::telegraph_above_the_toggle_limit_is_e1341` |
| E1350 | `cli/emi::c17_short_run_has_no_quasi_peak` | `cli/emi::c6_c9_c10_errors` |
| E1351 | `cli/emi::c2_c4_detectors_agree_on_a_sine` | `cli/emi::c6_c9_c10_errors` |
| E1352 | `cli/emi::c5_c7_c16_limit_of_class_b` | `cli/emi::c6_c9_c10_errors` |
| E1353 | `cli/emi::c2_c4_detectors_agree_on_a_sine` | `cli/emi::c6_c9_c10_errors` |
| E1354 | `cli/emi::own_limit_file_and_chosen_detectors` | `cli/emi::c6_c9_c10_errors` |
| E1355 | `cli/emi::c2_c4_detectors_agree_on_a_sine` | `cli/emi::files_that_are_no_result` |
| E1360 | `route/route::up_to_63_copper_layers_read_and_route` | `route/route::c12_missing_and_broken_boards` |
| E1361 | `route/route::c1_c6_small_board_routes_completely_and_input_stays` | `route/route::c11_grid_limits` |
| E1362 | `route/route::c7_resume_after_pass_2_equals_an_uninterrupted_run` | `route/route::c8_resume_with_the_state_of_another_board` |
| E1363 | `route/route::c1_c6_small_board_routes_completely_and_input_stays` | `route/route::c14_out_equal_to_input_is_refused` |
| E1364 | `route/route::nets_option_routes_only_the_listed_nets` | `route/route::unknown_net_and_bad_config` |
| E1365 | `route/post::c6_stitch_gnd_on_the_pitch_inside_the_zone` | `route/post::c7_stitch_on_a_net_without_zone_is_e1365` |
| E1366 | `route/route::json_result_and_progress_lines` | `route/route::files_that_cannot_be_written_are_e1366` |
| E1367 | `route/route::c3_power_class_tracks_are_half_a_millimetre` | `route/route::unknown_net_and_bad_config` |
| E1368 | `route/route::c7_resume_after_pass_2_equals_an_uninterrupted_run` | `route/route::c8_resume_with_the_state_of_another_board` |
| E1369 | `route/route::c1_c6_small_board_routes_completely_and_input_stays` | `route/route::extreme_grid_is_too_many_cells_at_once` |
| E1370 | `core/inductor_types::c3_saturable_inductor_integrates_the_flux_of_the_table` | `library/invalid/E1370_l_vs_current_rises` |
| E1371 | `core/inductor_types::c5_inverse_coupling_lowers_the_phase_ripple` | `library/invalid/E1371_coupling_k` |
| E1372 | `core/inductor_types::c9_spiral_inductance_from_geometry` | `library/invalid/E1372_spiral_diameters` |
| E1471 | `library/valid/limits` | `library/invalid/E1471_limit_without_bound` |
| E1472 | `library/valid/limits` | `library/invalid/E1472_limit_min_above_max` |
| E1450 | `cli/netlist_k_f::c1_secondary_takes_k_times_the_primary_voltage` | `cli/netlist_k_f::c2_bad_k_lines_are_rejected` |
| E1451 | `cli/netlist_k_f::c1_secondary_takes_k_times_the_primary_voltage` | `cli/netlist_k_f::c2_bad_k_lines_are_rejected` |
| E1452 | `cli/netlist_k_f::c1_secondary_takes_k_times_the_primary_voltage` | `cli/netlist_k_f::c2_bad_k_lines_are_rejected` |
| E1453 | `cli/netlist_k_f::c1_secondary_takes_k_times_the_primary_voltage` | `cli/netlist_k_f::c2_bad_k_lines_are_rejected` |
| E1454 | `cli/netlist_k_f::c1_secondary_takes_k_times_the_primary_voltage` | `cli/netlist_k_f::c2_bad_k_lines_are_rejected` |
| E1455 | `cli/netlist_k_f::c1_secondary_takes_k_times_the_primary_voltage` | `cli/netlist_k_f::c2_bad_k_lines_are_rejected` |
| E1456 | `cli/netlist_k_f::c1_secondary_takes_k_times_the_primary_voltage` | `cli/netlist_k_f::c2_bad_k_lines_are_rejected` |
| E1457 | `cli/netlist_k_f::c3_f_mirrors_twice_the_sensed_current` | `cli/netlist_k_f::c4_bad_f_lines_are_rejected` |
| E1458 | `cli/netlist_k_f::c3_f_mirrors_twice_the_sensed_current` | `cli/netlist_k_f::c4_bad_f_lines_are_rejected` |
| E1459 | `cli/netlist_k_f::c3_f_mirrors_twice_the_sensed_current` | `cli/netlist_k_f::c4_bad_f_lines_are_rejected` |
| E1380 | `layout/stray::c13_voltage_of_a_drum_equals_the_hand_value` | `layout/stray::c8_unknown_victim_net` |
| E1381 | `layout/stray::c13_voltage_of_a_drum_equals_the_hand_value` | `layout/stray::part_file_that_cannot_be_used_is_e1381` |
| E1390 | `cli/calc_sizing::wire_material_temperature_and_default_drop` | `cli/calc_sizing::c2_c3_drop_that_cannot_be_met` |
| E1391 | `cli/calc_sizing::c1_wire_by_voltage_drop` | `cli/calc_sizing::c2_c3_drop_that_cannot_be_met` |
| E1392 | `cli/calc_sizing::c8_ripple_and_inductance` | `cli/calc_sizing::c9_buck_only_lowers` |
| E1400 | `cli/power::file_and_firmware_together` | `cli/power::c13_stimulus_file_errors` |
| E1401 | `cli/power::c04_clock_scales_the_current` | `cli/power::c13_stimulus_file_errors` |
| E1402 | `cli/power::messages_of_the_firmware` | `cli/power::c12_part_without_data` |
| E1410 | `cli/live::c15_a_fast_reader_gets_every_line` | `cli/live::c8_c9_c10_errors` |
| E1411 | `cli/live::c15_a_fast_reader_gets_every_line` | `cli/live::c8_c9_c10_errors` |
| E1412 | `cli/live::steps_have_no_seed` | `cli/live::c8_c9_c10_errors` |
| E1420 | `cli/live_board::c1_c8_a_moved_capacitor_gives_one_line_per_check` | `cli/live_board::c9_a_locked_board_is_an_error_line` |
| E1430 | `mcp/create_part::a_second_part_leaves_the_first_one_alone` | `mcp/create_part::c2_an_existing_part_is_refused` |
| E1431 | `mcp/create_part::c1_c12_three_files_and_no_errors` | `mcp/create_part::c5_other_ids_are_refused` |
| E1432 | `mcp/create_part::c1_c12_three_files_and_no_errors` | `mcp/create_part::c4_pins_and_pads_have_to_match` |
| E1433 | `mcp/create_part::the_pads_of_every_package_keep_their_distance` | `mcp/create_part::c6_unknown_packages_are_refused` `mcp/create_part::t380_rows_keep_their_distance_at_the_corners` |
| E1434 | `mcp/create_part::c1_c12_three_files_and_no_errors` | `mcp/create_part::c11_a_long_source_is_refused` `mcp/create_part::t380_the_source_of_a_fuse_point_is_a_citation` |
| E1421 | `cli/live_board::chosen_checks_and_a_file_as_target` | `cli/live_board::c3_wrong_command_lines` |
| E1422 | `cli/live_board::c4_c7_a_longer_trace_has_a_larger_drop` | `cli/live_board::c5_elements_that_are_not_in_the_netlist` |
| E1423 | `cli/live_board::c4_c7_a_longer_trace_has_a_larger_drop` | `cli/live_board::c5_elements_that_are_not_in_the_netlist` |
| E1424 | `layout/live::loop_inductance_as_in_the_tool` | `layout/live::loop_inductance_as_in_the_tool` |
| `[[live.param]]` | `layout/live::trace_resistance_from_the_copper` | `layout/live::wrong_live_entries` |
| `[thermal]` | `layout/thermal::a_board_cools_by_convection_as_the_exponential` | `layout/thermal::wrong_config_values` |
| `[[heat_source]]` | `layout/thermal::c13_input_is_the_loss_of_the_copper_and_of_the_part` | `layout/thermal::c14_unknown_names` `layout/thermal::wrong_config_values` |
| `[[fixed_temperature]]` | `layout/thermal::heat_into_a_held_place_and_from_it` | `layout/thermal::c14_unknown_names` `layout/thermal::setup_errors_are_e0903` |
| E1440 | `cli/test_cmd::c8_all_keys_parse` | `cli/test_cmd::c9_invalid_tests` |
| E1441 | `cli/test_cmd::c6_one_test` | `cli/test_cmd::c7_unknown_test` |
| E1442 | `cli/test_cmd::c10_failure_time_and_value` | `cli/test_cmd::c13_unknown_probe_text` |
| E1443 | `cli/test_cmd::c16_output_csv` | `cli/test_cmd::c17_output_needs_one_test` |
| E1460 | `cli/cache::changes_without_effect_on_values_are_hits` | `cli/cache::reuse_takes_a_fitting_file_only` |
| W1460 | `cli/cache::second_run_is_a_hit_with_the_same_output` | `cli/cache::damaged_entry_is_simulated_again` |
| E1461 | `cli/cache::reuse_takes_a_file_whose_start_drops_no_row` | `cli/cache::reuse_refuses_a_file_without_the_rows_before_the_start` |
| W1461 | `cli/cache::second_run_is_a_hit_with_the_same_output` | `cli/cache::unwritable_cache_folder_is_a_warning` |
| E1470 | `cli/part_limits::c1_a_value_above_the_limit_is_an_error_and_the_run_goes_on` `cli/part_limits::a_limit_without_a_number_is_violated` | `cli/part_limits::c2_c7_below_and_at_the_limit_is_no_violation` |
| W1470 | `cli/part_limits::c10_c11_ratings_warn_and_off` | `cli/part_limits::c2_c7_below_and_at_the_limit_is_no_violation` |
| E1480 | `layout/coil::c1_straight_track_has_the_values_of_the_formula` | `layout/coil::c3_use_tracks_ignores_zones` |
| E1481 | `layout/coil::c6_two_layers_with_a_via` | `layout/coil::c14_ends_on_two_nets` |
| E1482 | `cli/pcb_coils::c7_c12_step_into_the_coil` | `cli/pcb_coils::c8_c9_errors_in_the_netlist` |
| E1483 | `cli/pcb_coils::path_counts_from_the_file_with_the_line` | `cli/pcb_coils::c8_c9_errors_in_the_netlist` |
| E1484 | `layout/coil::c4_square_spiral_is_near_the_wheeler_formula` | `layout/coil::c16_too_many_pieces` |
| E1485 | `layout/coil::both_ends_on_the_same_two_nets` | `layout/coil::both_ends_on_the_same_two_nets` |
| E1486 | `layout/coil::c5_the_direction_of_the_current_counts` `layout/coil::pads_as_ends_and_a_sharp_corner` | `layout/coil::a_grid_that_closes_a_gap_is_refused` |
| E1487 | `layout/coil::netlist_has_one_subcircuit_per_coil` | `layout/coil::netlist_has_one_subcircuit_per_coil` |
| E1488 | `spice/board::a_source_gives_the_values` | `spice/board::a_deck_without_a_source_is_refused` |
| E1489 | `cli/pcb_coils::c7_c12_step_into_the_coil` | `cli/pcb_coils::c8_c9_errors_in_the_netlist` |
| E1490 | `cli/import_kicad::c1_r8_example_runs_like_the_hand_written_netlist` | `cli/import_kicad::c12_broken_projects` |
| E1491 | `cli/import_kicad::c7_ic_left_out_of_the_simulation` | `cli/import_kicad::c6_ic_without_a_model` |
| E1492 | `cli/import_kicad::c2_hierarchy_units_bus_rotation_equal_kicad` | `cli/import_kicad::c12_broken_projects` |
| E1493 | `cli/import_kicad::c4_project_file_before_sim_fields_before_value` | `cli/import_kicad::c5_project_file_names_a_symbol_that_is_not_there` |
| E1494 | `cli/import_kicad::c1_r8_example_runs_like_the_hand_written_netlist` | `cli/import_kicad::c12_broken_projects` |
| E1495 | `cli/import_kicad::c2_hierarchy_units_bus_rotation_equal_kicad` | `cli/import_kicad::c12_broken_projects` |
| E1496 | `cli/import_kicad::c4_project_file_before_sim_fields_before_value` | `cli/import_kicad::project_file_errors` |
| E1497 | `cli/import_kicad::c4_project_file_before_sim_fields_before_value` | `cli/import_kicad::sim_fields_that_cannot_be_used` |
| E1498 | `cli/import_kicad::c1_r8_example_runs_like_the_hand_written_netlist` | `cli/import_kicad::c13_file_that_does_not_exist` |
| W1490 | `cli/import_kicad::c9_board_that_matches` | `cli/import_kicad::c8_pad_on_another_net_in_the_board` |
| E1500 | `cli/project_sidecar::c19_check_of_the_clean_example_writes_nothing` | `cli/project_sidecar::c23_unknown_keys_and_the_old_table_name` |
| E1501 | `cli/project_sidecar::c1_values_in_other_forms_and_features_are_the_hand_written_card` | `cli/project_sidecar::c8_wrong_drives_and_stimuli` `cli/project_sidecar::c21_format_version` |
| E1502 | `cli/project_sidecar::c21_format_version` | `cli/project_sidecar::c21_format_version` |
| E1503 | `cli/project_sidecar::c1_a_device_on_nets_is_the_hand_written_card` | `cli/project_sidecar::c2_devices_need_a_library_and_the_keys` |
| E1504 | `cli/project_sidecar::c1_a_device_on_nets_is_the_hand_written_card` | `cli/project_sidecar::c2_names_values_and_nets_of_devices` |
| E1505 | `cli/project_sidecar::c24_the_example_checks_runs_and_passes_without_touching_kicad` | `cli/project_sidecar::c2_unknown_part_and_twice_the_same_name` |
| E1506 | `cli/project_sidecar::c1_a_device_on_nets_is_the_hand_written_card` | `cli/project_sidecar::c2_names_values_and_nets_of_devices` |
| E1507 | `cli/project_sidecar::c3_connector_pins_are_the_nets_of_the_kicad_export` | `cli/project_sidecar::c2_names_values_and_nets_of_devices` |
| E1508 | `cli/project_sidecar::c1_a_device_on_nets_is_the_hand_written_card` | `cli/project_sidecar::c2_names_values_and_nets_of_devices` |
| E1509 | `cli/project_sidecar::c3_connector_pins_are_the_nets_of_the_kicad_export` | `cli/project_sidecar::c4_connector_pins_need_a_good_kicad_export` |
| E1510 | `cli/project_sidecar::c4_connector_pins_need_a_good_kicad_export` | `cli/project_sidecar::c4_connector_pins_need_a_good_kicad_export` |
| E1511 | `cli/project_sidecar::c3_connector_pins_are_the_nets_of_the_kicad_export` | `cli/project_sidecar::c4_wrong_connector_pins_and_part_pins` |
| E1512 | `cli/project_sidecar::c3_connector_pins_are_the_nets_of_the_kicad_export` | `cli/project_sidecar::c4_wrong_connector_pins_and_part_pins` |
| E1513 | `cli/project_sidecar::c4_wrong_connector_pins_and_part_pins` | `cli/project_sidecar::c4_connector_pins_need_a_good_kicad_export` |
| E1514 | `cli/project_sidecar::c3_connector_pins_are_the_nets_of_the_kicad_export` | `cli/project_sidecar::c4_wrong_connector_pins_and_part_pins` `cli/project_sidecar::c25_open_battery_pin_in_the_example` |
| E1515 | `cli/project_sidecar::c3_connector_pins_are_the_nets_of_the_kicad_export` | `cli/project_sidecar::c4_wrong_connector_pins_and_part_pins` |
| E1516 | `cli/project_sidecar::c1_a_device_on_nets_is_the_hand_written_card` | `cli/project_sidecar::c2_devices_need_a_library_and_the_keys` |
| E1517 | `cli/project_sidecar::c1_values_in_other_forms_and_features_are_the_hand_written_card` | `cli/project_sidecar::c14_text_that_is_no_word_of_a_netlist_line` |
| E1520 | `cli/project_sidecar::c7_drive_in_the_project_file_is_the_stim_line` | `cli/project_sidecar::c8_wrong_drives_and_stimuli` |
| E1521 | `cli/project_sidecar::c7_drive_in_the_project_file_is_the_stim_line` | `cli/project_sidecar::c8_wrong_drives_and_stimuli` `cli/project_sidecar::c20_three_kinds_of_problem_at_once` |
| E1525 | `cli/project_sidecar::c5_device_probe_passes_and_fails_in_its_unit` | `cli/project_sidecar::c6_unknown_device_signal_and_wrong_unit` |
| E1530 | `cli/project_sidecar::c11_sweep_of_a_global_parameter_and_two_sweeps` | `cli/project_sidecar::c12_wrong_sweeps` |
| E1531 | `cli/project_sidecar::c11_sweep_of_a_device_parameter_is_the_step_line` | `cli/project_sidecar::c12_wrong_sweep_forms_and_values` |
| E1532 | `cli/project_sidecar::c11_sweep_of_a_device_parameter_is_the_step_line` | `cli/project_sidecar::c12_wrong_sweeps` |
| E1533 | `cli/project_sidecar::c11_sweep_of_a_device_parameter_is_the_step_line` | `cli/project_sidecar::c12_wrong_sweeps` |
| E1534 | `cli/project_sidecar::c11_sweep_of_a_device_parameter_is_the_step_line` | `cli/project_sidecar::c12_wrong_sweeps` |
| E1535 | `cli/project_sidecar::c15_test_runs_once_at_nominal_with_one_notice` | `cli/project_sidecar::c14_wrong_tolerance` |
| E1536 | `cli/project_sidecar::c11_sweep_of_a_global_parameter_and_two_sweeps` | `cli/project_sidecar::c12_wrong_sweeps` |
| E1537 | `cli/project_sidecar::c11_sweep_of_a_device_parameter_is_the_step_line` | `cli/project_sidecar::c12_sweep_on_a_parameter_of_a_step_line_of_the_netlist` |
| E1540 | `cli/project_sidecar::c13_tolerance_is_tol_and_mc` | `cli/project_sidecar::c14_wrong_tolerance` |
| E1541 | `cli/project_sidecar::c13_tolerance_is_tol_and_mc` | `cli/project_sidecar::c14_wrong_tolerance` |
| E1542 | `cli/project_sidecar::c13_tolerance_is_tol_and_mc` | `cli/project_sidecar::c14_wrong_tolerance` |
| E1543 | `cli/project_sidecar::c13_worst_case_in_the_file` | `cli/project_sidecar::c14_wrong_tolerance` |
| E1544 | `cli/project_sidecar::c13_worst_case_in_the_file` | `cli/project_sidecar::c14_wrong_tolerance` |
| E1545 | `cli/project_sidecar::c13_tolerance_is_tol_and_mc` | `cli/project_sidecar::t336_c4_device_parameters_without_tolerance` |
| E1546 | `cli/project_sidecar::c13_tolerance_is_tol_and_mc` | `cli/project_sidecar::c14_wrong_tolerance` |
| E1547 | `cli/project_sidecar::c13_tolerance_is_tol_and_mc` | `cli/project_sidecar::c14_sweep_and_tolerance_do_not_run_together` |
| E1548 | `cli/project_sidecar::c13_tolerance_is_tol_and_mc` | `cli/project_sidecar::c14_wrong_tolerance` |
| E1550 | `layout/parasitics::c13_a_net_of_the_config_must_exist` | `cli/board_parasitics::c13_an_unknown_net_of_the_config` |
| E1551 | `layout/capacitance::c5_c6_a_microstrip_fits_hammerstad_and_jensen` | `cli/board_capacitance::c4_errors_end_with_exit_1` |
| E1552 | `cli/board_coupling::c7_ten_coils` | `cli/board_coupling::c8_the_same_copper_twice_is_not_physical` |
