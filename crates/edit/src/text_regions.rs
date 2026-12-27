//! Geometry-based regions and mixed-style rewriting of existing text.

use super::{
    BlockStyle, Dict, Document, EditError, EmbeddedFace, HashMap, LineEdit, MAX_TYPE3_GLYPHS, Matrix, Metrics, Object, Op, PdfString, Pieces,
    RangeStyle, TextBlock, TextLine, Type3Glyph, builtin_thai_choice, coincident_ops, content_streams, fallback_face, first_op_after_damage,
    japanese_glyph_from, kept_words, leans_right, needs_type3, no_fallback_font, no_glyph_for, page_dict, paragraph_separator, reveal_ops,
    rewritten_contents, roomier_clips, row_break, row_end, same_base_font, same_font, source_encodes, source_family, source_program, source_show,
    source_space, source_width, splice, strip_subset_tag, type3_faces, type3_glyph, union, word_lines, write_type3_glyphs,
};

#[path = "text_regions/flow.rs"]
mod flow;
#[path = "text_regions/grouping.rs"]
mod grouping;
#[path = "text_regions/hyphens.rs"]
mod hyphens;
#[path = "text_regions/joined.rs"]
mod joined;
#[path = "text_regions/ocr_words.rs"]
mod ocr_words;
#[path = "text_regions/reading.rs"]
mod reading;
#[path = "text_regions/styled.rs"]
mod styled;
#[path = "text_regions/syllables.rs"]
mod syllables;

pub use flow::draft_wraps;
pub(super) use flow::with_source_rows;
pub(super) use grouping::{alignment_frame, group_blocks, group_reading_blocks, is_centred, opens_with_marker};
pub use joined::{arabic_from_right, has_arabic, joins_letters};
pub(super) use ocr_words::rewrite_changed_words;
pub(super) use reading::in_paragraphs;
pub(super) use styled::{existing_gap, rewrite_styled_block, row_sources, source_row_step};
