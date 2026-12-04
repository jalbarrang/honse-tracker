pub fn mood_label(m: i32) -> &'static str {
    match m {
        5 => "\u{2b06}\u{2b06} Great",
        4 => "\u{2b06} Good",
        3 => "\u{27a1} Normal",
        2 => "\u{2b07} Bad",
        1 => "\u{2b07}\u{2b07} Terrible",
        _ => "???",
    }
}

pub fn motivation_color(m: i32) -> (u8, u8, u8) {
    match m {
        5 => (255, 200, 50),
        4 => (100, 220, 100),
        3 => (200, 200, 200),
        2 => (100, 150, 255),
        1 => (255, 70, 70),
        _ => (200, 200, 200),
    }
}
