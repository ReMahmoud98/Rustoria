//! Rust-owned GLES2 shader sources for the Android renderer adapter.

/// Stable built-in terrain shader interface shared by source and GLES program setup.
pub const TERRAIN_POSITION_ATTRIBUTE: &str = "aPosition";
pub const TERRAIN_COLOR_ATTRIBUTE: &str = "aColor";
pub const TERRAIN_UV_ATTRIBUTE: &str = "aUv";
pub const TERRAIN_ATLAS_TILE_ATTRIBUTE: &str = "aAtlasTile";
pub const TERRAIN_ATLAS_UNIFORM: &str = "uAtlas";
pub const TERRAIN_MVP_UNIFORM: &str = "uMvp";
pub const TERRAIN_CHUNK_OFFSET_UNIFORM: &str = "uChunkOffset";
pub const DROPPED_ITEM_UV_ATTRIBUTE: &str = "aUv";
pub const DROPPED_ITEM_ATLAS_UNIFORM: &str = "uAtlas";
pub const TERRAIN_POSITION_ATTRIBUTE_LOCATION: u32 = 0;
pub const TERRAIN_COLOR_ATTRIBUTE_LOCATION: u32 = 1;
pub const TERRAIN_UV_ATTRIBUTE_LOCATION: u32 = 2;
pub const TERRAIN_ATLAS_TILE_ATTRIBUTE_LOCATION: u32 = 3;
pub const DROPPED_ITEM_UV_ATTRIBUTE_LOCATION: u32 = 1;

/// Built-in solid-color villager model shader with interleaved float position and RGBA8 color.
pub const VILLAGER_MODEL_VERTEX_SHADER: &str = r#"
attribute vec3 aPosition;
attribute vec4 aColor;
uniform mat4 uMvp;
varying vec4 vColor;
void main() {
    vec3 world = vec3(
        aPosition.x * 0.0175,
        aPosition.y * 0.0175 - 1.12,
        aPosition.z * 0.0175
    );
    gl_Position = uMvp * vec4(world, 1.0);
    vColor = aColor;
}
"#;

pub const VILLAGER_MODEL_FRAGMENT_SHADER: &str = r#"
precision mediump float;
varying vec4 vColor;
void main() {
    gl_FragColor = vColor;
}
"#;

/// Built-in target outline raster policy; GLES state is restored after drawing.
pub const TARGET_OUTLINE_LINE_WIDTH: f32 = 2.0;

/// Vertex shader for packed voxel chunk vertices.
pub const TERRAIN_VERTEX_SHADER: &str = r#"
attribute vec3 aPosition;
attribute vec3 aColor;
attribute vec2 aUv;
attribute float aAtlasTile;
uniform mat4 uMvp;
uniform vec2 uChunkOffset;
varying vec3 vColor;
varying vec2 vBlockUv;
varying float vAtlasTile;
void main() {
    vec3 p = vec3(
        (aPosition.x / 16.0 + uChunkOffset.x) * 0.28,
        aPosition.y * 0.0175 - 1.12,
        (aPosition.z / 16.0 + uChunkOffset.y) * 0.28
    );
    gl_Position = uMvp * vec4(p, 1.0);
    vColor = aColor;
    vBlockUv = aUv;
    vAtlasTile = aAtlasTile;
}
"#;

/// Vertex shader for fixed-point dropped-item cubes. Item vertices use 1/256
/// block precision; X/Z are chunk-local and Y is world-local.
pub const DROPPED_ITEM_VERTEX_SHADER: &str = r#"
attribute vec3 aPosition;
attribute vec2 aUv;
uniform mat4 uMvp;
uniform vec2 uChunkOffset;
varying vec2 vUv;
void main() {
    vec3 p = vec3(
        (aPosition.x / 4096.0 + uChunkOffset.x) * 0.28,
        (aPosition.y / 256.0) * 0.0175 - 1.12,
        (aPosition.z / 4096.0 + uChunkOffset.y) * 0.28
    );
    gl_Position = uMvp * vec4(p, 1.0);
    vUv = aUv;
}
"#;

pub const DROPPED_ITEM_FRAGMENT_SHADER: &str = r#"
precision mediump float;
uniform sampler2D uAtlas;
varying vec2 vUv;
void main() {
    vec4 texel = texture2D(uAtlas, vUv);
    if (texel.a < 0.5) discard;
    gl_FragColor = texel;
}
"#;

/// Atlas-backed terrain fragment shader. UVs repeat in block units and
/// transparent atlas texels are discarded before depth is written.
pub const TERRAIN_FRAGMENT_SHADER: &str = r#"
precision mediump float;
uniform sampler2D uAtlas;
varying vec3 vColor;
varying vec2 vBlockUv;
varying float vAtlasTile;
void main() {
    if (vAtlasTile > 254.5) {
        gl_FragColor = vec4(vColor, 1.0);
    } else {
        float tile = floor(vAtlasTile + 0.5);
        vec2 tileOrigin = vec2(mod(tile, 16.0), floor(tile / 16.0)) * 16.0;
        vec2 texel = tileOrigin + fract(vBlockUv) * 16.0 + vec2(0.5);
        vec4 sampleColor = texture2D(uAtlas, texel / 256.0);
        if (sampleColor.a < 0.5) discard;
        gl_FragColor = vec4(sampleColor.rgb, 1.0);
    }
}
"#;

/// Returns a built-in shader by stable numeric kind for the JNI adapter.
pub const fn terrain_shader_source(kind: u8) -> Option<&'static str> {
    match kind {
        0 => Some(TERRAIN_VERTEX_SHADER),
        1 => Some(TERRAIN_FRAGMENT_SHADER),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_distinct_attribute_locations(position: u32, color: u32) {
        assert_ne!(position, color);
    }

    fn assert_valid_outline_width(width: f32) {
        assert!(width.is_finite() && width > 0.0);
    }

    #[test]
    fn terrain_shader_sources_expose_the_expected_gles_contract() {
        let vertex = terrain_shader_source(0).unwrap();
        let fragment = terrain_shader_source(1).unwrap();

        for required in [
            TERRAIN_POSITION_ATTRIBUTE,
            TERRAIN_COLOR_ATTRIBUTE,
            TERRAIN_MVP_UNIFORM,
            TERRAIN_CHUNK_OFFSET_UNIFORM,
            "gl_Position",
        ] {
            assert!(
                vertex.contains(required),
                "missing vertex symbol: {required}"
            );
        }
        assert_distinct_attribute_locations(
            TERRAIN_POSITION_ATTRIBUTE_LOCATION,
            TERRAIN_COLOR_ATTRIBUTE_LOCATION,
        );
        assert_valid_outline_width(TARGET_OUTLINE_LINE_WIDTH);
        assert!(fragment.contains("precision mediump float"));
        assert!(fragment.contains("gl_FragColor"));
        assert!(fragment.contains("varying vec3 vColor"));
        assert!(vertex.contains("attribute vec2 aUv"));
        assert!(vertex.contains("attribute float aAtlasTile"));
        assert!(fragment.contains("fract(vBlockUv)"));
        assert!(fragment.contains("sampleColor.a < 0.5"));
        assert!(terrain_shader_source(2).is_none());
        assert!(DROPPED_ITEM_VERTEX_SHADER.contains("aPosition.x / 4096.0"));
        assert!(DROPPED_ITEM_VERTEX_SHADER.contains("attribute vec2 aUv"));
        assert!(DROPPED_ITEM_FRAGMENT_SHADER.contains("texture2D(uAtlas, vUv)"));
        assert!(DROPPED_ITEM_FRAGMENT_SHADER.contains("texel.a < 0.5"));
        assert!(DROPPED_ITEM_VERTEX_SHADER.contains("aPosition.y / 256.0"));
        assert!(VILLAGER_MODEL_VERTEX_SHADER.contains("attribute vec4 aColor"));
        assert!(VILLAGER_MODEL_VERTEX_SHADER.contains("uMvp"));
        assert!(VILLAGER_MODEL_FRAGMENT_SHADER.contains("gl_FragColor = vColor"));
    }
}
