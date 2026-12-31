use blue_data::project::{ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml};

// R-H01 and SL-H06, matching Electron's blueshare-resource-acceptance.test.ts.
pub const SYNTH: &str = r#"<instrument type="blue.orchestra.BlueSynthBuilder"><name>Keys</name>
<graphicInterface><uniqueNameManager defaultPrefix="bsbObj" nameIndex="8"/></graphicInterface>
<bsbParameterList/></instrument>"#;
pub const EFFECT: &str = r#"<effect><name>Level</name><code>  aout1 = ain1  </code>
<bsbParameterList><parameter uniqueId="level-id" name="level" value="0.75"/></bsbParameterList></effect>"#;
pub const ROLL: &str = r#"<soundObject type="blue.soundObject.PianoRoll"><name>Melody</name>
<timeUnit>6</timeUnit></soundObject>"#;

// A missing style selects the classic UDO signature.
pub const UDO: &str = "<udo><opcodeName>Invert</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes><codeBody>  aIn xin\n\txout -aIn\n </codeBody></udo>";

pub fn canonical(xml: &str, kind: ResourceKind) -> String {
    let load = read_resource_xml(
        xml,
        &ResourceSource {
            kind,
            origin: ResourceOrigin::Library,
            label: "Reopened library".into(),
            id_prefix: "library".into(),
        },
    );
    load.value.expect("supported library resource").save_xml()
}
