use ropey::Rope;
use tree_sitter::{InputEdit, Parser, Point, Tree};

/// Reparse a rope by streaming its chunks straight into Tree-sitter — no
/// whole-buffer `String` snapshot per edit. Pass the edited old tree to reuse
/// unchanged subtrees.
pub fn reparse(parser: &mut Parser, rope: &Rope, old_tree: Option<&Tree>) -> Tree {
    let mut callback = |byte: usize, _pos: Point| -> &[u8] {
        if byte >= rope.len_bytes() {
            return &[];
        }
        let (chunk, chunk_start, _, _) = rope.chunk_at_byte(byte);
        &chunk.as_bytes()[byte - chunk_start..]
    };
    parser.parse_with(&mut callback, old_tree).expect("parse")
}

/// A byte-range text replacement — the lowest level of mutation. Intents
/// compile down to a sequence of these.
#[derive(Clone, Debug)]
pub struct RawEdit {
    pub start: usize,
    pub old_end: usize,
    pub new_text: String,
}

/// Tree-sitter `Point` columns are byte offsets within a line, so we can derive
/// them directly from byte positions.
pub fn point_of(rope: &Rope, byte: usize) -> Point {
    let line = rope.byte_to_line(byte);
    let line_start = rope.line_to_byte(line);
    Point::new(line, byte - line_start)
}

/// Apply one edit to the rope in place and return the `InputEdit` describing it,
/// for feeding to Tree-sitter's incremental reparse. Positions before the edit
/// are read from the current rope; the new-end position is read after mutating.
pub fn apply_edit(rope: &mut Rope, e: &RawEdit) -> InputEdit {
    let start_position = point_of(rope, e.start);
    let old_end_position = point_of(rope, e.old_end);

    let cs = rope.byte_to_char(e.start);
    let ce = rope.byte_to_char(e.old_end);
    rope.remove(cs..ce);
    rope.insert(cs, &e.new_text);

    let new_end_byte = e.start + e.new_text.len();
    let new_end_position = point_of(rope, new_end_byte);

    InputEdit {
        start_byte: e.start,
        old_end_byte: e.old_end,
        new_end_byte,
        start_position,
        old_end_position,
        new_end_position,
    }
}
