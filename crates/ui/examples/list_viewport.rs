//! Run with `cargo run -p codeweaver-ui --example list_viewport`.

use codeweaver_ui::list::ListViewport;

fn main() {
    let height = 240.0;
    let list = ListViewport::new(1000, height, 24.0);
    let first = list.reveal(0, 499);
    println!("Visible rows: {:?}", list.visible(first));
    if let Some(scrollbar) = list.scrollbar(first, height) {
        println!(
            "Scrollbar thumb: top={:.1}, height={:.1}",
            scrollbar.thumb_top, scrollbar.thumb_height
        );
        println!(
            "First row after dragging to the bottom: {}",
            scrollbar.first_at(height)
        );
    }
}
