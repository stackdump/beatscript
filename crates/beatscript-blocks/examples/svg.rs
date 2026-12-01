//! Draw a program's display list as SVG (what a host draws), for looking at: `cargo run --example svg -- prog.beatscript > out.svg`.
use beatscript_blocks::*;
fn main() {
    let path = std::env::args().nth(1).expect("a program");
    let src = std::fs::read_to_string(path).unwrap();
    let mut ws = Workspace::from_text(&src).unwrap();
    let w: f32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1400.0);
    let h: f32 = std::env::args().nth(3).and_then(|s| s.parse().ok()).unwrap_or(1000.0);
    if let Some(g) = std::env::args().nth(4) { ws.set_palette_group(&g); }
    let dl = ws.layout(Viewport { x: 0.0, y: 0.0, w, h, scale: 1.0, play: None });
    println!("<svg xmlns='http://www.w3.org/2000/svg' width='{w}' height='{h}' viewBox='0 0 {w} {h}'><rect width='100%' height='100%' fill='#ffffff'/>");
    let c = |r: &Rgba| { let v = r.0; format!("rgba({},{},{},{:.3})", v >> 24, (v >> 16) & 255, (v >> 8) & 255, (v & 255) as f32 / 255.0) };
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    for op in &dl.ops {
        match op {
            Op::Path { d, fill, stroke, stroke_width, .. } => println!("<path d='{d}' fill='{}' stroke='{}' stroke-width='{stroke_width}'/>", c(fill), c(stroke)),
            Op::Text { x, y, text, size, color, bold, mono, .. } => println!("<text x='{x}' y='{y}' font-size='{size}' fill='{}' font-family='{}' font-weight='{}' xml:space='preserve'>{}</text>", c(color), if *mono { "DejaVu Sans Mono, monospace" } else { "DejaVu Sans, sans-serif" }, if *bold { "bold" } else { "normal" }, esc(text)),
            Op::Cell { x, y, w, h, color, .. } => println!("<rect x='{x}' y='{y}' width='{w}' height='{h}' rx='3' fill='{}'/>", c(color)),
            Op::Highlight { d, color, .. } => println!("<path d='{d}' fill='none' stroke='{}' stroke-width='3'/>", c(color)),
        }
    }
    println!("</svg>");
}
