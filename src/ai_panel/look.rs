//! Цвета страницы Google для шапки панели.

pub const PROBE: &str = r#"(() => {
    if (!document.body) return null;
    const style = getComputedStyle(document.body);
    return { bg: style.backgroundColor, text: style.color };
})()"#;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Look {
    pub bg: String,
    pub text: String,
}

impl Look {
    pub fn parse(raw: &str) -> Option<Self> {
        let look = serde_json::from_str::<Self>(raw).ok()?;
        (opaque(&look.bg) && opaque(&look.text)).then_some(look)
    }
}

fn opaque(color: &str) -> bool {
    let Some(inner) = color.strip_prefix("rgb(").and_then(|c| c.strip_suffix(')')) else {
        return false;
    };
    let mut parts = inner.split(',');
    (0..3).all(|_| parts.next().is_some_and(|p| p.trim().parse::<u8>().is_ok()))
        && parts.next().is_none()
}

#[cfg(test)]
#[test]
fn takes_only_plain_colors() {
    assert!(Look::parse(r#"{"bg":"rgb(34, 36, 42)","text":"rgb(232, 234, 242)"}"#).is_some());
    for bad in [
        r#"{"bg":"rgb(1, 2, 3); color: red","text":"rgb(1, 2, 3)"}"#,
        r#"{"bg":"rgb(1, 2, 300)","text":"rgb(1, 2, 3)"}"#,
        r#"{"bg":"red","text":"rgb(1, 2, 3)"}"#,
        r#"{"text":"rgb(1, 2, 3)"}"#,
        "null",
    ] {
        assert_eq!(Look::parse(bad), None, "{bad}");
    }
}
