use super::*;

#[test]
fn inspection_choice_is_valid_when_real_prefix_has_nonstandard_name() {
    // Given an actual prefix whose directory was named by the user.
    let fixture = Fixture::new();
    let chosen = fixture._temp.path().join("chosen-prefix");
    fs::create_dir_all(chosen.join("drive_c")).unwrap();
    let settings = AppSettings {
        prefix_overrides: vec![fixture.override_for(chosen)],
        ..AppSettings::default()
    };
    // When the settings boundary validates the explicit inspection choice.
    let result = crate::settings::validate(&settings);
    // Then structure, not a guessed basename, establishes the directory kind.
    assert_eq!(result, Ok(()));
}

#[test]
fn inspection_path_is_available_when_real_prefix_has_nonstandard_name() {
    // Given a readable explicit prefix outside Steam's naming convention.
    let fixture = Fixture::new();
    let chosen = fixture._temp.path().join("chosen-prefix");
    fs::create_dir_all(chosen.join("drive_c")).unwrap();
    let settings = AppSettings {
        prefix_overrides: vec![fixture.override_for(chosen.clone())],
        ..AppSettings::default()
    };
    // When fresh installation-qualified resolution inspects that choice.
    let result = fixture.resolve(&settings);
    // Then the actual chosen directory retains local-inspection provenance.
    assert_eq!(
        result.inspection,
        PrefixResolution::Located(PrefixLocation {
            path: chosen,
            source: PrefixSource::LocalInspection,
            availability: PrefixAvailability::Available,
        })
    );
}
