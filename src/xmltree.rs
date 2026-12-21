use std::collections::HashMap;

use crate::error::{CusticonError, Result};

pub const SVG_NS: &str = "http://www.w3.org/2000/svg";
pub const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
pub const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

const KNOWN_PREFIXES: [(&str, &str); 9] = [
    (XML_NS, "xml"),
    ("http://www.w3.org/1999/xhtml", "html"),
    ("http://www.w3.org/1999/02/22-rdf-syntax-ns#", "rdf"),
    ("http://schemas.xmlsoap.org/wsdl/", "wsdl"),
    ("http://www.w3.org/2001/XMLSchema", "xs"),
    ("http://www.w3.org/2001/XMLSchema-instance", "xsi"),
    ("http://purl.org/dc/elements/1.1/", "dc"),
    (SVG_NS, ""),
    (XLINK_NS, "xlink"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    pub namespace: Option<String>,
    pub local: String,
}

impl Name {
    pub fn plain(local: &str) -> Self {
        Self {
            namespace: None,
            local: local.to_owned(),
        }
    }

    pub fn svg(local: &str) -> Self {
        Self::in_namespace(SVG_NS, local)
    }

    pub fn xlink(local: &str) -> Self {
        Self::in_namespace(XLINK_NS, local)
    }

    pub fn in_namespace(namespace: &str, local: &str) -> Self {
        Self {
            namespace: Some(namespace.to_owned()),
            local: local.to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub name: Name,
    pub attributes: Vec<(Name, String)>,
    pub text: String,
    pub tail: String,
    pub children: Vec<Element>,
}

impl Element {
    pub fn new(name: Name) -> Self {
        Self {
            name,
            attributes: Vec::new(),
            text: String::new(),
            tail: String::new(),
            children: Vec::new(),
        }
    }

    pub fn svg(local: &str, attributes: &[(&str, &str)]) -> Self {
        let mut element = Self::new(Name::svg(local));
        for (key, value) in attributes {
            element.set(Name::plain(key), (*value).to_owned());
        }
        element
    }

    pub fn get(&self, name: &Name) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn get_plain(&self, local: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key.namespace.is_none() && key.local == local)
            .map(|(_, value)| value.as_str())
    }

    pub fn set(&mut self, name: Name, value: String) {
        match self.attributes.iter_mut().find(|(key, _)| *key == name) {
            Some(slot) => slot.1 = value,
            None => self.attributes.push((name, value)),
        }
    }

    pub fn set_plain(&mut self, local: &str, value: String) {
        self.set(Name::plain(local), value);
    }

    pub fn remove_attribute(&mut self, name: &Name) {
        self.attributes.retain(|(key, _)| key != name);
    }

    pub fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a Element)) {
        visit(self);
        for child in &self.children {
            child.walk(visit);
        }
    }

    pub fn walk_mut(&mut self, visit: &mut impl FnMut(&mut Element)) {
        visit(self);
        for child in &mut self.children {
            child.walk_mut(visit);
        }
    }

    pub fn remove_descendants_where(&mut self, remove: &impl Fn(&Element) -> bool) {
        self.children.retain(|child| !remove(child));
        for child in &mut self.children {
            child.remove_descendants_where(remove);
        }
    }
}

pub fn max_depth_exceeds(root: &Element, limit: usize) -> bool {
    let mut stack = vec![(root, 1_usize)];
    while let Some((element, depth)) = stack.pop() {
        if depth > limit {
            return true;
        }
        stack.extend(element.children.iter().map(|child| (child, depth + 1)));
    }
    false
}

fn utf16_to_string(bytes: &[u8], big_endian: bool) -> Result<String> {
    if !bytes.len().is_multiple_of(2) {
        return Err(CusticonError::invalid_icon("invalid UTF-16 data"));
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            if big_endian {
                u16::from_be_bytes(*pair)
            } else {
                u16::from_le_bytes(*pair)
            }
        })
        .collect();
    String::from_utf16(&units).map_err(CusticonError::invalid_icon)
}

fn declared_encoding(data: &[u8]) -> Option<String> {
    if !data.starts_with(b"<?xml") {
        return None;
    }
    let end = data.windows(2).position(|pair| pair == b"?>")?;
    let declaration = String::from_utf8_lossy(&data[..end]).into_owned();
    let lowered = declaration.to_ascii_lowercase();
    let after = &declaration[lowered.find("encoding")? + "encoding".len()..];
    let after = after.trim_start().strip_prefix('=')?.trim_start();
    let quote = after.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &after[1..];
    Some(rest[..rest.find(quote)?].to_owned())
}

fn decode_document(data: &[u8]) -> Result<String> {
    if let Some(rest) = data.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8(rest.to_vec()).map_err(CusticonError::invalid_icon);
    }
    if let Some(rest) = data.strip_prefix(&[0xFF, 0xFE]) {
        return utf16_to_string(rest, false);
    }
    if let Some(rest) = data.strip_prefix(&[0xFE, 0xFF]) {
        return utf16_to_string(rest, true);
    }
    let encoding = declared_encoding(data).map(|name| name.to_ascii_lowercase());
    match encoding.as_deref() {
        None | Some("utf-8" | "utf8") => {
            String::from_utf8(data.to_vec()).map_err(CusticonError::invalid_icon)
        }
        Some("us-ascii" | "ascii") => {
            if data.is_ascii() {
                Ok(data.iter().map(|byte| char::from(*byte)).collect())
            } else {
                Err(CusticonError::invalid_icon(
                    "not well-formed (invalid token)",
                ))
            }
        }
        Some("iso-8859-1" | "iso_8859-1" | "latin1" | "latin-1" | "l1") => {
            Ok(data.iter().map(|byte| char::from(*byte)).collect())
        }
        Some(other) => Err(CusticonError::invalid_icon(format!(
            "unknown encoding: {other}"
        ))),
    }
}

fn convert_node(node: roxmltree::Node<'_, '_>) -> Element {
    let tag = node.tag_name();
    let mut element = Element::new(Name {
        namespace: tag.namespace().map(str::to_owned),
        local: tag.name().to_owned(),
    });
    for attribute in node.attributes() {
        element.attributes.push((
            Name {
                namespace: attribute.namespace().map(str::to_owned),
                local: attribute.name().to_owned(),
            },
            attribute.value().to_owned(),
        ));
    }
    for child in node.children() {
        if child.is_element() {
            element.children.push(convert_node(child));
        } else if child.is_text() {
            let text = child.text().unwrap_or_default();
            match element.children.last_mut() {
                Some(last) => last.tail.push_str(text),
                None => element.text.push_str(text),
            }
        }
    }
    element
}

pub fn parse(data: &[u8]) -> Result<Element> {
    let text = decode_document(data)?;
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        nodes_limit: 1_000_000,
        ..roxmltree::ParsingOptions::default()
    };
    let document = roxmltree::Document::parse_with_options(&text, options)
        .map_err(CusticonError::invalid_icon)?;
    Ok(convert_node(document.root_element()))
}

fn escape_text(text: &str, output: &mut String) {
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            other => output.push(other),
        }
    }
}

fn escape_attribute(text: &str, output: &mut String) {
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\r' => output.push_str("&#13;"),
            '\n' => output.push_str("&#10;"),
            '\t' => output.push_str("&#09;"),
            other => output.push(other),
        }
    }
}

struct Qualifier {
    declared: Vec<(String, String)>,
    prefixes: HashMap<String, String>,
}

impl Qualifier {
    fn collect(root: &Element) -> Self {
        let mut qualifier = Self {
            declared: Vec::new(),
            prefixes: HashMap::new(),
        };
        root.walk(&mut |element| {
            qualifier.register(&element.name);
            for (key, _) in &element.attributes {
                qualifier.register(key);
            }
        });
        qualifier
    }

    fn register(&mut self, name: &Name) {
        let Some(namespace) = &name.namespace else {
            return;
        };
        if self.prefixes.contains_key(namespace) {
            return;
        }
        let prefix = KNOWN_PREFIXES
            .iter()
            .find(|(uri, _)| uri == namespace)
            .map(|(_, prefix)| (*prefix).to_owned())
            .unwrap_or_else(|| format!("ns{}", self.declared.len()));
        if prefix != "xml" {
            self.declared.push((namespace.clone(), prefix.clone()));
        }
        self.prefixes.insert(namespace.clone(), prefix);
    }

    fn qualified(&self, name: &Name) -> String {
        let prefix = name
            .namespace
            .as_ref()
            .and_then(|namespace| self.prefixes.get(namespace))
            .filter(|prefix| !prefix.is_empty());
        match prefix {
            Some(prefix) => format!("{prefix}:{}", name.local),
            None => name.local.clone(),
        }
    }
}

fn write_element(
    element: &Element,
    qualifier: &Qualifier,
    declarations: Option<&[(String, String)]>,
    output: &mut String,
) {
    let tag = qualifier.qualified(&element.name);
    output.push('<');
    output.push_str(&tag);
    if let Some(declarations) = declarations {
        for (uri, prefix) in declarations {
            output.push_str(" xmlns");
            if !prefix.is_empty() {
                output.push(':');
                output.push_str(prefix);
            }
            output.push_str("=\"");
            escape_attribute(uri, output);
            output.push('"');
        }
    }
    for (key, value) in &element.attributes {
        output.push(' ');
        output.push_str(&qualifier.qualified(key));
        output.push_str("=\"");
        escape_attribute(value, output);
        output.push('"');
    }
    if element.text.is_empty() && element.children.is_empty() {
        output.push_str(" />");
    } else {
        output.push('>');
        escape_text(&element.text, output);
        for child in &element.children {
            write_element(child, qualifier, None, output);
        }
        output.push_str("</");
        output.push_str(&tag);
        output.push('>');
    }
    escape_text(&element.tail, output);
}

pub fn serialize(root: &Element) -> String {
    let qualifier = Qualifier::collect(root);
    let mut declarations = qualifier.declared.clone();
    declarations.sort_by(|left, right| left.1.cmp(&right.1));
    let mut output = String::new();
    write_element(root, &qualifier, Some(&declarations), &mut output);
    output
}
