//! Text metrics: a fixed advance table, so every host lays out alike whatever font it draws with.

/// The advance of one character, in ems, for the UI's sans-serif face.
fn advance(c: char) -> f32 {
    match c {
        'i' | 'l' | 'j' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' | '`' => 0.28,
        'f' | 't' | 'r' | 'I' | '(' | ')' | '[' | ']' | ' ' | '/' | '\\' | '-' => 0.34,
        'm' | 'w' | 'M' | 'W' | '@' => 0.83,
        '0'..='9' => 0.56,
        'A'..='Z' => 0.66,
        '~' | '=' | '+' | '<' | '>' | '*' | '^' | '#' | '$' | '%' | '&' | '_' => 0.58,
        _ if c.is_ascii() => 0.53,
        _ => 0.6,
    }
}

/// The width of `s` at `size` px, in the sans face or the monospace one (0.6 em a character).
pub fn text_width(s: &str, size: f32, mono: bool) -> f32 {
    if mono {
        s.chars().count() as f32 * 0.6 * size
    } else {
        s.chars().map(advance).sum::<f32>() * size
    }
}
