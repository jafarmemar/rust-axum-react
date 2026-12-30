use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Ltr,
    Rtl,
    Auto,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
            Self::Auto => "auto",
        }
    }
}

/// Static keys come from templates. Their values may come from the request's data.
#[derive(Clone, Copy, Default)]
pub struct Head<'a> {
    pub title: Option<&'a str>,
    pub lang: Option<&'a str>,
    pub dir: Option<Direction>,
    pub names: &'a [(&'static str, &'a str)],
    pub properties: &'a [(&'static str, &'a str)],
}

impl Head<'_> {
    pub const EMPTY: Self = Self {
        title: None,
        lang: None,
        dir: None,
        names: &[],
        properties: &[],
    };
}

#[derive(Serialize, Default)]
pub struct ResolvedHead<'a> {
    pub title: &'a str,
    pub lang: Option<&'a str>,
    pub dir: Option<Direction>,
    pub canonical: &'a str,
    pub names: BTreeMap<&'static str, &'a str>,
    pub properties: BTreeMap<&'static str, &'a str>,
}

impl<'a> ResolvedHead<'a> {
    pub fn resolve(canonical: &'a str, layers: &[Head<'a>]) -> Self {
        let mut head = Self {
            canonical,
            ..Self::default()
        };
        for layer in layers {
            head.lang = layer.lang.or(head.lang);
            head.dir = layer.dir.or(head.dir);
            if let Some(title) = layer.title {
                head.title = title;
            }
            head.names.extend(layer.names.iter().copied());
            head.properties.extend(layer.properties.iter().copied());
        }
        // Derive social fallbacks only after resolving the final page.
        head.properties.entry("og:title").or_insert(head.title);
        head.properties.entry("og:url").or_insert(canonical);
        if let Some(description) = head.names.get("description") {
            head.properties
                .entry("og:description")
                .or_insert(description);
        }
        head
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_field_inherits_independently() {
        let site = Head {
            title: Some("Site"),
            names: &[("robots", "index"), ("description", "Default")],
            ..Head::EMPTY
        };
        let layout = Head {
            title: Some("Layout"),
            lang: Some("en-US"),
            dir: Some(Direction::Ltr),
            names: &[("robots", "noindex")],
            ..Head::EMPTY
        };
        let page = Head {
            title: Some("Page"),
            dir: Some(Direction::Rtl),
            properties: &[("og:title", "Social")],
            ..Head::EMPTY
        };
        let head = ResolvedHead::resolve("/", &[site, layout, page]);
        assert_eq!(head.title, "Page");
        assert_eq!(head.lang, Some("en-US"));
        assert_eq!(head.dir.unwrap().as_str(), "rtl");
        assert!(ResolvedHead::resolve("/", &[site]).dir.is_none());
        assert_eq!(head.names["robots"], "noindex");
        assert_eq!(head.names["description"], "Default");
        assert_eq!(head.properties["og:title"], "Social");
        assert_eq!(head.properties["og:description"], "Default");
        assert_eq!(ResolvedHead::resolve("/", &[site, layout]).title, "Layout");
        assert_eq!(
            ResolvedHead::resolve("/", &[site, Head::EMPTY]).title,
            "Site"
        );
        assert_eq!(
            ResolvedHead::resolve("/", &[site, layout, site]).names["robots"],
            "index"
        );
    }
}
