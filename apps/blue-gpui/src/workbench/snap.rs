//! Display labels shared by the project and piano roll grids.
//! The two editors resolve their snap intervals in different time contexts.
pub(super) fn snap_label(value: &str) -> (&'static str, &'static str) {
    match value {
        "BAR" => ("Musical", "Bar"),
        "HALF" => ("Musical", "1/2"),
        "EIGHTH" => ("Musical", "1/8"),
        "SIXTEENTH" => ("Musical", "1/16"),
        "THIRTY_SECOND" => ("Musical", "1/32"),
        "SIXTY_FOURTH" => ("Musical", "1/64"),
        "QUARTER_TRIPLET" => ("Triplets", "1/4T"),
        "EIGHTH_TRIPLET" => ("Triplets", "1/8T"),
        "SIXTEENTH_TRIPLET" => ("Triplets", "1/16T"),
        "ONE_SECOND" => ("Time", "1 sec"),
        "HUNDRED_MS" => ("Time", "100 ms"),
        "TEN_MS" => ("Time", "10 ms"),
        "ONE_MS" => ("Time", "1 ms"),
        "FRAME" => ("SMPTE", "Frame"),
        "SAMPLE" => ("Samples", "Sample"),
        "AUTO" => ("", "Auto"),
        _ => ("Musical", "Beat"),
    }
}
