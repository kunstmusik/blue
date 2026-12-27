//! One test program for every integration suite, so they compile and link once.
//! Add a new suite as `tests/<name>.rs` and list it here.
//! Run one suite with `pnpm rust:test --test all <name>::`.

mod arrangement;
mod audio_clip_editing;
mod audio_clip_relink;
mod audio_clip_stretch;
mod audio_repair;
mod automation_points;
mod automation_range;
mod blue_live;
mod blue_live_generation;
mod blue_x7_authoring;
mod blue_x7_live;
mod bsb_entries;
mod bsb_labels;
mod bsb_legacy;
mod bsb_performance;
mod bsb_preset_authoring;
mod bsb_properties;
mod bsb_selections;
mod bsb_structure;
mod clip_timeline;
mod clips_editing;
mod clips_graph;
mod clips_playback;
mod clips_transfer;
mod csd;
mod csound_import;
mod effect_editing;
mod effect_snapshots;
mod effect_transfer;
mod effect_udos;
mod engine_plan;
mod events9;
mod freeze;
mod generator_editing;
mod historical_ids;
mod historical_timing;
mod historical_units;
mod historical_versions;
mod host5;
mod instrument_channels;
mod instrument_exchange;
mod instrument_targets;
mod instrument_udos;
mod ladspa;
mod layers;
mod legacy_audio_layers;
mod legacy_panning;
mod legacy_patterns;
mod library_instrument_automation;
mod library_instruments_effects;
mod line_editing;
mod lines9;
mod live_automation_plan;
mod live_control_edits;
mod live_engine_plan;
mod live_machine_plan;
mod live_mixer;
mod live_mixer_identity;
mod live_mixer_routing;
mod live_switches;
mod machine_apply;
mod machine_conversions;
mod machine_opcodes;
mod machines10;
mod markers;
mod meter_generation;
mod midi_input;
mod mixer_gates;
mod mixer_inserts;
mod mixer_live_classes;
mod mixer_meters;
mod mixer_ordering;
mod mixer_precision;
mod mixer_routing;
mod mixer_sends;
mod mixer_track_audio;
mod mixer_writers;
mod note_processor_editing;
mod object_properties;
mod objects7;
mod operations;
mod orchestra4;
mod pattern_grid;
#[path = "piano_roll/main.rs"]
mod piano_roll;
mod placement;
mod playback4;
mod poly_aliases;
mod prepared_track_score;
mod processor_aliases;
mod processor_mappings;
mod processors7;
mod processors8;
mod project;
mod project4;
mod project_code;
mod project_library;
mod project_library_editing;
mod project_properties;
mod project_udo_conversion;
mod project_udo_definitions;
mod project_udos;
mod resource_editing;
mod resource_preview;
mod retained_sound_objects;
mod runtime_meters;
mod scheduled_score;
mod score4;
mod score_audition;
mod score_automation;
mod score_automation_owners;
mod score_layer_metadata;
mod score_layout;
mod score_object_test;
mod score_timing_editing;
mod scratch_pad;
mod script_instrument_authoring;
mod script_needs;
mod script_score_editing;
mod selection;
mod selection_objective;
mod shared_mixer_routing;
mod sound_object_editing;
mod stock_score;
mod structure;
mod targets;
mod time;
mod timeline;
mod track_apply;
mod track_instrument_editing;
mod track_instruments;
mod tracker9;
mod udo_exchange;
mod widgets7;
mod xml_limits;
mod zak_generation;

/// Cargo no longer finds suites by itself, so a file missing above would never run.
#[test]
fn every_suite_is_listed() {
    let listed = include_str!("all.rs");
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let is_file_suite = path.is_file() && path.extension().is_some_and(|kind| kind == "rs");
        let is_dir_suite =
            path.is_dir() && (path.join("main.rs").is_file() || path.join("mod.rs").is_file());
        let name = path.file_stem().unwrap().to_str().unwrap();
        if (is_file_suite || is_dir_suite) && name != "all" {
            assert!(
                listed.lines().any(|line| line == format!("mod {name};")),
                "Add `mod {name};` to tests/all.rs"
            );
        }
    }
}
