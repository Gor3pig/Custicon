use std::collections::HashMap;
use std::fs;
use std::path::Path;

const DEFAULT_SECTION: &str = "DEFAULT";
const NEWLINES: [char; 2] = ['\n', '\r'];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Desktop,
    DesktopAnyCase,
    Flatpak,
}

impl Dialect {
    fn separates(self, character: char) -> bool {
        character == '=' || (self == Self::Flatpak && character == ':')
    }

    fn key(self, name: &str) -> String {
        match self {
            Self::Desktop => name.to_owned(),
            Self::DesktopAnyCase | Self::Flatpak => name.to_lowercase(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IniFile {
    dialect: Dialect,
    sections: HashMap<String, HashMap<String, String>>,
}

fn header(line: &str) -> Option<&str> {
    let (name, _) = line.strip_prefix('[')?.rsplit_once(']')?;
    (!name.is_empty()).then_some(name)
}

fn is_comment(line: &str) -> bool {
    line.starts_with(['#', ';'])
}

impl IniFile {
    pub fn read(path: &Path, dialect: Dialect) -> Option<Self> {
        Self::parse(&fs::read_to_string(path).ok()?, dialect)
    }

    pub fn parse(text: &str, dialect: Dialect) -> Option<Self> {
        let mut file = Self {
            dialect,
            sections: HashMap::new(),
        };
        let mut section: Option<String> = None;
        let mut key: Option<String> = None;
        let mut indent = 0;
        for line in text.replace("\r\n", "\n").split(NEWLINES) {
            let content = line.trim();
            let present = section.as_ref().zip(key.as_ref());
            if content.is_empty() {
                if let Some((section, key)) = present {
                    file.extend(section, key, "");
                }
                continue;
            }
            if is_comment(content) {
                continue;
            }
            let line_indent = line.chars().take_while(|c| c.is_whitespace()).count();
            if let Some((section, key)) = present
                && line_indent > indent
            {
                file.extend(section, key, content);
                continue;
            }
            indent = line_indent;
            if let Some(name) = header(content) {
                file.sections.entry(name.to_owned()).or_default();
                section = Some(name.to_owned());
                key = None;
                continue;
            }
            let (name, value) = content.split_once(|c| dialect.separates(c))?;
            let name = dialect.key(name.trim_end());
            if name.is_empty() {
                return None;
            }
            file.sections
                .get_mut(section.as_ref()?)?
                .insert(name.clone(), value.trim().to_owned());
            key = Some(name);
        }
        Some(file)
    }

    fn extend(&mut self, section: &str, key: &str, line: &str) {
        if let Some(value) = self.sections.get_mut(section).and_then(|s| s.get_mut(key)) {
            value.push('\n');
            value.push_str(line);
        }
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        let key = self.dialect.key(key);
        let values = self.sections.get(section)?;
        values
            .get(&key)
            .or_else(|| self.sections.get(DEFAULT_SECTION)?.get(&key))
            .map(|value| value.trim_end())
    }
}
