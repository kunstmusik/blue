use super::{Content, Node, ROOT_ID, ROOT_NAME, decode, encode};

#[test]
fn xml_keeps_electron_shape_identity_order_and_significant_code() {
    let xml = r#"<?xml version='1.0' encoding='UTF-8'?>
<customAccelerators>
  <customGroup name="A &quot;🎵&quot; &amp; B">
    <customAccelerator>
      <name>  Shared  </name>
      <signature> a<![CDATA[ &lt; ]]>	&lt;b&gt; ]]&gt;</signature>
    </customAccelerator>
  </customGroup>
    <customAccelerator>
      <name>  Shared  </name>
      <signature></signature>
    </customAccelerator>
</customAccelerators>
"#;
    let (tree, count) = decode(xml).unwrap();
    assert_eq!(count, 3);
    let [group, sibling] = tree.children() else {
        panic!("wrong root order")
    };
    let [snippet] = group.children() else {
        panic!("missing snippet")
    };
    assert_eq!(group.id, "10000000-0000-4000-8000-000000000001");
    assert_eq!(snippet.id, "20000000-0000-4000-8000-000000000002");
    assert_eq!(sibling.id, "20000000-0000-4000-8000-000000000003");
    assert_eq!(snippet.name, "  Shared  ");
    assert_eq!(
        snippet.content,
        Content::Snippet(" a &lt; \t<b> ]]>".into())
    );
    assert_eq!(sibling.content, Content::Snippet(String::new()));
    let canonical = encode(&tree).unwrap();
    assert_eq!(
        canonical,
        xml.replace("<![CDATA[ &lt; ]]>", " &amp;lt; ")
            .replace("&lt;b&gt;", "&lt;b>")
    );
    assert_eq!(decode(&canonical).unwrap().0, tree);
}

#[test]
fn xml_preserves_literal_stored_cr_and_attribute_whitespace() {
    let value = |name: &str, content| Node {
        id: name.into(),
        name: name.into(),
        content,
    };
    let mut child = value("first", Content::Snippet("a\rb\r\nc\n\t".into()));
    child.name = "a\rb".into();
    let mut group = value("second", Content::Group(vec![child]));
    group.name = "name\twith\nwhitespace\r".into();
    let mut root = value(ROOT_NAME, Content::Root(vec![group]));
    root.id = ROOT_ID.into();

    let (reopened, _) = decode(&encode(&root).unwrap()).unwrap();
    let group = &reopened.children()[0];
    let snippet = &group.children()[0];
    assert_eq!(group.name, "name\twith\nwhitespace\r");
    assert_eq!(snippet.name, "a\rb");
    assert_eq!(snippet.content, Content::Snippet("a\rb\r\nc\n\t".into()));
}

#[test]
fn xml_rejects_malformed_unknown_and_overdepth_inputs() {
    let folder = |body| format!("<customAccelerators>{body}</customAccelerators>");
    for invalid in [
        "<bad/>".into(),
        "<customAccelerators unsupported=\"x\"/>".into(),
        "<customAccelerators xmlns=\"urn:wrong\"/>".into(),
        "<!DOCTYPE customAccelerators [<!ENTITY foo 'bar'>]><customAccelerators/>".into(),
        folder("<customGroup/>"),
        folder("<customGroup name=\" \"/>"),
        folder("<customGroup name=\"Folder\"><![CDATA[unexpected]]></customGroup>"),
        folder("<customAccelerator><name>N</name><name>D</name><signature/></customAccelerator>"),
        folder("<customAccelerator><name>N</name><signature><br/></signature></customAccelerator>"),
        folder("<customAccelerator><name>N</name><signature attr=\"x\"/></customAccelerator>"),
        folder("<customAccelerator><name>N</name></customAccelerator>"),
        format!(
            "<customAccelerators>{}{}</customAccelerators>",
            "<customGroup name=\"s\">".repeat(65),
            "</customGroup>".repeat(65)
        ),
    ] {
        assert!(decode(&invalid).is_err(), "{invalid}");
    }
}
