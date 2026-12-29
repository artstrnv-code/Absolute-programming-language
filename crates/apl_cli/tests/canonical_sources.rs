#[test]
fn canonical_graphics_sources_parse() {
    for (name, source) in [
        ("gfx", include_str!("../../../libraries/gfx.apl")),
        ("winABS", include_str!("../../../libraries/winABS.apl")),
    ] {
        apl_parser::parse_program(source)
            .unwrap_or_else(|error| panic!("canonical {name} source did not parse: {error:?}"));
    }
}
