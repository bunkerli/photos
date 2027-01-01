//! An XML document kept exactly as it was written, so single elements or attributes can be
//! changed and everything else written back as it was: what XMP sidecars are read and patched
//! with (`bunkerli_photos::xmp`), and merged property by property (`conflict::sidecar`).

use quick_xml::Reader;
use quick_xml::escape::unescape;
use quick_xml::events::Event;


#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Element(Element),
    Text(String),
    Cdata(String),
    Comment(String),
    /// A declaration, processing instruction or doctype, kept as written between `<` and `>`.
    Raw(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub name: String,
    /// Name, value and the quote it was written with.
    pub attrs: Vec<(String, String, char)>,
    pub children: Vec<Node>,
    pub self_closing: bool,
}

impl Element {
    pub fn text(&self) -> String {
        let mut s = String::new();
        for c in &self.children {
            match c {
                Node::Text(t) | Node::Cdata(t) => s.push_str(t),
                Node::Element(e) => s.push_str(&e.text()),
                _ => {}
            }
        }
        s
    }

    pub fn descendants<'a>(&'a self, out: &mut Vec<&'a Element>) {
        for c in &self.children {
            if let Node::Element(e) = c {
                out.push(e);
                e.descendants(out);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Document {
    pub nodes: Vec<Node>,
}

fn strip_bom(xml: &str) -> String {
    xml.replace('\u{feff}', "")
}

impl Document {
    pub fn parse(xml: &str) -> Option<Document> {
        let xml = strip_bom(xml);
        let mut reader = Reader::from_str(&xml);
        reader.config_mut().trim_text(false);
        reader.config_mut().expand_empty_elements = false;
        let mut stack: Vec<Element> = Vec::new();
        let mut top: Vec<Node> = Vec::new();
        fn push(stack: &mut Vec<Element>, top: &mut Vec<Node>, node: Node) {
            match stack.last_mut() {
                Some(parent) => parent.children.push(node),
                None => top.push(node),
            }
        }
        fn element_of(e: &quick_xml::events::BytesStart, self_closing: bool) -> Option<Element> {
            let name = e.name().as_ref().to_owned();
            let mut attrs = Vec::new();
            for a in e.attributes().with_checks(false) {
                let a = a.ok()?;
                let key = a.key.as_ref().to_owned();
                let value = unescape(&a.value).ok()?.into_owned();
                attrs.push((key, value, '"'));
            }
            Some(Element { name, attrs, children: Vec::new(), self_closing })
        }
        // Text arrives in pieces split at every entity reference; a run is unescaped as one node.
        let mut run = String::new();
        loop {
            let event = reader.read_event().ok()?;
            match &event {
                Event::Text(t) => {
                    run.push_str(t);
                    continue;
                }
                Event::GeneralRef(r) => {
                    run.push('&');
                    run.push_str(r);
                    run.push(';');
                    continue;
                }
                _ if !run.is_empty() => {
                    push(&mut stack, &mut top, Node::Text(unescape(&run).ok()?.into_owned()));
                    run.clear();
                }
                _ => {}
            }
            match event {
                Event::Start(e) => stack.push(element_of(&e, false)?),
                Event::Empty(e) => {
                    let el = element_of(&e, true)?;
                    push(&mut stack, &mut top, Node::Element(el));
                }
                Event::End(_) => {
                    let el = stack.pop()?;
                    push(&mut stack, &mut top, Node::Element(el));
                }
                Event::CData(c) => push(&mut stack, &mut top, Node::Cdata(c.into_inner().into_owned())),
                Event::Comment(c) => push(&mut stack, &mut top, Node::Comment(c.as_ref().to_owned())),
                Event::Decl(d) => push(&mut stack, &mut top, Node::Raw(format!("?{}?", d.as_ref()))),
                Event::PI(p) => push(&mut stack, &mut top, Node::Raw(format!("?{}?", p.as_ref()))),
                Event::DocType(d) => push(&mut stack, &mut top, Node::Raw(format!("!DOCTYPE {}", d.as_ref()))),
                Event::Text(_) | Event::GeneralRef(_) => {}
                Event::Eof => break,
            }
        }
        if !stack.is_empty() {
            return None;
        }
        Some(Document { nodes: top })
    }

    pub fn root_elements(&self) -> Vec<&Element> {
        let mut out = Vec::new();
        for n in &self.nodes {
            if let Node::Element(e) = n {
                out.push(e);
                e.descendants(&mut out);
            }
        }
        out
    }

    pub fn description_mut(&mut self) -> Option<&mut Element> {
        fn find<'a>(nodes: &'a mut [Node]) -> Option<&'a mut Element> {
            for n in nodes {
                if let Node::Element(e) = n {
                    if e.name == "rdf:Description" {
                        return Some(e);
                    }
                    if let Some(found) = find(&mut e.children) {
                        return Some(found);
                    }
                }
            }
            None
        }
        find(&mut self.nodes)
    }

    pub fn to_xml_string(&self) -> String {
        fn text(s: &str) -> String {
            s.replace('&', "&amp;").replace('<', "&lt;").replace("]]>", "]]&gt;")
        }
        fn attr(s: &str, quote: char) -> String {
            let mut v = s.replace('&', "&amp;").replace('<', "&lt;");
            v = if quote == '"' { v.replace('"', "&quot;") } else { v.replace('\'', "&apos;") };
            v
        }
        fn write(out: &mut String, n: &Node) {
            match n {
                Node::Text(t) => out.push_str(&text(t)),
                Node::Cdata(t) => {
                    out.push_str("<![CDATA[");
                    out.push_str(t);
                    out.push_str("]]>");
                }
                Node::Comment(c) => {
                    out.push_str("<!--");
                    out.push_str(c);
                    out.push_str("-->");
                }
                Node::Raw(r) => {
                    out.push('<');
                    out.push_str(r);
                    out.push('>');
                }
                Node::Element(e) => {
                    out.push('<');
                    out.push_str(&e.name);
                    for (k, v, q) in &e.attrs {
                        out.push(' ');
                        out.push_str(k);
                        out.push('=');
                        out.push(*q);
                        out.push_str(&attr(v, *q));
                        out.push(*q);
                    }
                    if e.children.is_empty() && e.self_closing {
                        out.push_str("/>");
                    } else {
                        out.push('>');
                        for c in &e.children {
                            write(out, c);
                        }
                        out.push_str("</");
                        out.push_str(&e.name);
                        out.push('>');
                    }
                }
            }
        }
        let mut out = String::new();
        for n in &self.nodes {
            write(&mut out, n);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_split_at_entity_references_is_one_node_and_round_trips() {
        let xml = "<a t=\"x &amp; y\">p &lt; q &#38; r<b/>s</a>";
        let doc = Document::parse(xml).unwrap();
        let Node::Element(a) = &doc.nodes[0] else { panic!() };
        assert_eq!(a.attrs[0].1, "x & y");
        assert_eq!(a.children[0], Node::Text("p < q & r".into()));
        assert_eq!(a.children.len(), 3);
        assert_eq!(doc.to_xml_string(), "<a t=\"x &amp; y\">p &lt; q &amp; r<b/>s</a>");
        assert!(Document::parse("<a>&unknown;</a>").is_none());
    }
}
