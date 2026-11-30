use std::fmt::format;

use csscolorparser::Color;
use image::{self, ImageFormat};
use url::{Host, ParseError, Position, Url, form_urlencoded::parse};

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Kind {
    Text,
    Url,
    Iframe,
    Img,
    Color,
}

fn parse_url(input: &str) -> Option<(Url, String)> {
    match Url::parse(input) {
        Ok(url) => Some((url, input.to_string())),
        Err(ParseError::RelativeUrlWithoutBase) => {
            let url_wscheme = format!("https://{input}");
            let url_whscheme = Url::parse(&url_wscheme).ok()?;
            Some((url_whscheme, url_wscheme))
        }
        Err(_) => None,
    }
}

fn is_color(input: &str) -> bool {
    let css_prefix = ["#", "rgb(", "rgba(", "hsl(", "hsla("]
        .iter()
        .any(|prefix| input.starts_with(*prefix));
    css_prefix && csscolorparser::parse(input).is_ok()
}

fn is_web_format(format: ImageFormat) -> bool {
    matches!(
        format,
        ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::Gif
            | ImageFormat::WebP
            | ImageFormat::Avif
            | ImageFormat::Bmp
            | ImageFormat::Ico
    )
}

fn is_image(url: &Url) -> bool {
    ImageFormat::from_path(url.path()).is_ok_and(is_web_format)
}

fn youtube_id(url: &Url) -> Option<String> {
    let mut segments = url.path_segments()?;
    let id = match url.host_str()? {
        "youtu.be" => segments.next()?.to_string(),
        "www.youtube.com" | "youtube.com" | "m.youtube.com" => match segments.next()? {
            "watch" => url
                .query_pairs()
                .find(|(clave, _)| clave == "v")?
                .1
                .into_owned(),
            "shorts" | "embed" => segments.next()?.to_string(),
            _ => return None,
        },
        _ => return None,
    };
    let valid = id.len() == 11
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    valid.then_some(id)
}

fn is_web_url(url: &Url) -> bool {
    let domain_ok = match url.host() {
        Some(Host::Domain(domain)) => domain
            .rsplit_once('.')
            .is_some_and(|(_, tld)| tld.len() >= 2),
        _ => false,
    };
    matches!(url.scheme(), "http" | "https") && domain_ok
}
pub fn classify(s: &str) -> (Kind, String) {
    let input = s.trim();
    if is_color(input) {
        return (Kind::Color, input.to_string());
    }

    if let Some((url, content)) = parse_url(input)
        && is_web_url(&url)
    {
        if let Some(id) = youtube_id(&url) {
            return (Kind::Iframe, format!("https://www.youtube.com/embed/{id}"));
        }
        if is_image(&url) {
            return (Kind::Img, content);
        }
        return (Kind::Url, content);
    }
    (Kind::Text, input.to_string())
}
#[cfg(test)]
mod tests;
