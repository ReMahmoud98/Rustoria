//! Canonical packed terrain/outline vertex layout shared with the GLES adapter.

/// Packed terrain vertex size: three native-endian u16 coordinates, RGB bytes, and padding.
pub const PACKED_VERTEX_STRIDE: usize = 10;
pub const PACKED_POSITION_COMPONENTS: usize = 3;
pub const PACKED_POSITION_OFFSET: usize = 0;
pub const PACKED_COLOR_COMPONENTS: usize = 3;
pub const PACKED_COLOR_OFFSET: usize = 6;
pub const PACKED_PADDING_OFFSET: usize = 9;

const _: () =
    assert!(PACKED_POSITION_OFFSET + PACKED_POSITION_COMPONENTS * 2 <= PACKED_COLOR_OFFSET);
const _: () = assert!(PACKED_COLOR_OFFSET + PACKED_COLOR_COMPONENTS <= PACKED_PADDING_OFFSET);
const _: () = assert!(PACKED_PADDING_OFFSET + 1 == PACKED_VERTEX_STRIDE);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_vertex_fields_fit_the_shared_stride_without_overlap() {
        assert_eq!(PACKED_VERTEX_STRIDE, 10);
        assert_eq!(PACKED_POSITION_OFFSET, 0);
        assert_eq!(PACKED_POSITION_COMPONENTS, 3);
        assert_eq!(PACKED_COLOR_OFFSET, 6);
        assert_eq!(PACKED_COLOR_COMPONENTS, 3);
        assert_eq!(PACKED_PADDING_OFFSET, 9);
    }
}
