// Generate the desktop icon from the same monochrome path as the sidebar.
// Run from experiments/native with cargo run --release --example brand.
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};
fn main() {
    let svg = include_str!("../artwork/mark.svg");
    let path = svg
        .split_once("<path")
        .unwrap()
        .1
        .split_once("</svg>")
        .unwrap()
        .0;
    let xml = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="128" height="128">
      <defs><linearGradient id="lime" x2="0.5" y2="1"><stop stop-color="#ddfb96"/><stop offset="1" stop-color="#8fdb54"/></linearGradient></defs>
      <rect x="10" y="10" width="108" height="108" rx="25" fill="url(#lime)"/>
      <g transform="translate(22 22) scale(1.3125)"><path{path}</g></svg>"##
    );
    let tree = usvg::Tree::from_str(&xml, &usvg::Options::default()).unwrap();
    let mut map = Pixmap::new(1024, 1024).unwrap();
    resvg::render(&tree, Transform::from_scale(8., 8.), &mut map.as_mut());
    map.save_png("artwork/app-icon.png").unwrap();
}
