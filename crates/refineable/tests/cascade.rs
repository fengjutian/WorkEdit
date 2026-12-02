use refineable::{Cascade, IsEmpty, Refineable};

#[derive(Clone, Default, Refineable)]
struct EditorSettings {
    font_size: u32,
    #[refineable]
    search: SearchSettings,
}

#[derive(Clone, Default, Refineable)]
struct SearchSettings {
    case_sensitive: bool,
    whole_word: bool,
}

#[test]
fn later_layers_override_only_specified_fields() {
    let mut cascade = Cascade::<EditorSettings>::default();
    assert!(cascade.merged().is_empty());
    cascade.base().font_size = Some(14);
    cascade.base().search.whole_word = Some(true);

    let project = cascade.reserve();
    cascade.set(
        project,
        Some(EditorSettingsRefinement {
            font_size: Some(18),
            search: SearchSettingsRefinement {
                case_sensitive: Some(true),
                ..Default::default()
            },
        }),
    );

    let settings = EditorSettings::from_cascade(&cascade);
    assert_eq!(settings.font_size, 18);
    assert!(settings.search.case_sensitive);
    assert!(settings.search.whole_word);

    cascade.set(project, None);
    assert_eq!(EditorSettings::from_cascade(&cascade).font_size, 14);
}
