//! The icons as an AssetSource: `icons/<name>.svg` serves a Lucide line icon (one 1.75
//! stroke, as on the phone); GPUI draws it as a mask tinted with the element's text colour.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString, Styled, Svg, px, svg};

use crate::icons_lucide::ICONS;
use crate::theme::size;

/// Serves `icons/<name>.svg` for every name in icons_lucide.rs.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let name = path
            .strip_prefix("icons/")
            .and_then(|p| p.strip_suffix(".svg"));
        Ok(name
            .and_then(body)
            .map(|b| Cow::Owned(wrap(b).into_bytes())))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .map(|(name, _)| self::path(name))
            .filter(|p| p.starts_with(path))
            .collect())
    }
}

fn body(name: &str) -> Option<&'static str> {
    ICONS.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

fn wrap(body: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"##,
        size::ICON_STROKE
    )
}

/// The asset path of an icon.
pub fn path(name: &str) -> SharedString {
    format!("icons/{name}.svg").into()
}

/// An icon at the step icon's size (override with `.size(…)`); colour it with `.text_color(…)`.
pub fn icon(name: &str) -> Svg {
    svg()
        .path(path(name))
        .size(px(size::STEP_ICON()))
        .flex_none()
}

#[cfg(test)]
mod tests {
    use super::{Assets, path};
    use gpui::AssetSource;

    #[test]
    fn serves_known_icons_only() {
        let svg = Assets.load(&path("arrow-up")).unwrap().unwrap();
        let text = String::from_utf8(svg.into_owned()).unwrap();
        assert!(text.contains("stroke-width=\"1.75\"") && text.contains("m5 12 7-7 7 7"));
        assert!(Assets.load("icons/nope.svg").unwrap().is_none());
        assert!(Assets.load("fonts/arrow-up.svg").unwrap().is_none());
        let all = crate::icons_lucide::ICONS.len();
        assert_eq!(Assets.list("icons/").unwrap().len(), all);
    }
}
