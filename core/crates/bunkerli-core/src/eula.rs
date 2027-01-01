//! The end-user licence agreement every app shows before sign-in (features.md "End-user licence
//! agreement"). Raising `VERSION` makes every app ask again.

pub const VERSION: u32 = 1;

pub const TEXT: &str = include_str!("../eula.md");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub heading: String,
    pub paragraphs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Eula {
    pub version: u32,
    pub title: String,
    pub sections: Vec<Section>,
}

/// The agreement as a title and sections of paragraphs; the text before the first `##` is a
/// section without a heading.
pub fn eula() -> Eula {
    let mut title = String::new();
    let mut sections = vec![Section { heading: String::new(), paragraphs: vec![] }];
    let mut paragraph = String::new();
    let flush = |paragraph: &mut String, sections: &mut Vec<Section>| {
        if !paragraph.is_empty() {
            sections.last_mut().unwrap().paragraphs.push(std::mem::take(paragraph));
        }
    };
    for line in TEXT.lines().map(str::trim) {
        if let Some(heading) = line.strip_prefix("## ") {
            flush(&mut paragraph, &mut sections);
            sections.push(Section { heading: heading.to_string(), paragraphs: vec![] });
        } else if let Some(heading) = line.strip_prefix("# ") {
            title = heading.to_string();
        } else if line.is_empty() {
            flush(&mut paragraph, &mut sections);
        } else {
            if !paragraph.is_empty() {
                paragraph.push(' ');
            }
            paragraph.push_str(line);
        }
    }
    flush(&mut paragraph, &mut sections);
    sections.retain(|s| !s.heading.is_empty() || !s.paragraphs.is_empty());
    Eula { version: VERSION, title, sections }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_text_into_titled_sections_of_paragraphs() {
        let eula = eula();
        assert_eq!(eula.title, "Bunkerli End-User Licence Agreement");
        assert!(eula.sections[0].heading.is_empty());
        assert!(eula.sections[0].paragraphs[0].starts_with(&format!("Version {VERSION},")));
        let data = eula.sections.iter().find(|s| s.heading == "No guarantee about your data").unwrap();
        assert_eq!(data.paragraphs.len(), 2);
        assert!(eula.sections.iter().all(|s| s.paragraphs.iter().all(|p| !p.contains('\n') && !p.starts_with('#'))));
    }
}
