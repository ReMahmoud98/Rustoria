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

/// One required GLES vertex attribute and its fixed link-time location.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShaderAttributeBinding {
    pub name: &'static str,
    pub location: u32,
}

/// Complete built-in program interface. Rust owns source, attribute bindings,
/// and required uniforms; GLES only performs context-bound compilation/linking.
#[derive(Clone, Copy, Debug)]
pub struct ShaderProgramContract {
    pub vertex_source: &'static str,
    pub fragment_source: &'static str,
    pub attributes: &'static [ShaderAttributeBinding],
    pub uniforms: &'static [&'static str],
}

pub const TERRAIN_ATTRIBUTE_BINDINGS: [ShaderAttributeBinding; 4] = [
    ShaderAttributeBinding {
        name: TERRAIN_POSITION_ATTRIBUTE,
        location: TERRAIN_POSITION_ATTRIBUTE_LOCATION,
    },
    ShaderAttributeBinding {
        name: TERRAIN_COLOR_ATTRIBUTE,
        location: TERRAIN_COLOR_ATTRIBUTE_LOCATION,
    },
    ShaderAttributeBinding {
        name: TERRAIN_UV_ATTRIBUTE,
        location: TERRAIN_UV_ATTRIBUTE_LOCATION,
    },
    ShaderAttributeBinding {
        name: TERRAIN_ATLAS_TILE_ATTRIBUTE,
        location: TERRAIN_ATLAS_TILE_ATTRIBUTE_LOCATION,
    },
];

pub const DROPPED_ITEM_ATTRIBUTE_BINDINGS: [ShaderAttributeBinding; 2] = [
    ShaderAttributeBinding {
        name: TERRAIN_POSITION_ATTRIBUTE,
        location: TERRAIN_POSITION_ATTRIBUTE_LOCATION,
    },
    ShaderAttributeBinding {
        name: DROPPED_ITEM_UV_ATTRIBUTE,
        location: DROPPED_ITEM_UV_ATTRIBUTE_LOCATION,
    },
];

pub const VILLAGER_ATTRIBUTE_BINDINGS: [ShaderAttributeBinding; 2] = [
    ShaderAttributeBinding {
        name: TERRAIN_POSITION_ATTRIBUTE,
        location: TERRAIN_POSITION_ATTRIBUTE_LOCATION,
    },
    ShaderAttributeBinding {
        name: TERRAIN_COLOR_ATTRIBUTE,
        location: TERRAIN_COLOR_ATTRIBUTE_LOCATION,
    },
];

pub const TERRAIN_PROGRAM_CONTRACT: ShaderProgramContract = ShaderProgramContract {
    vertex_source: TERRAIN_VERTEX_SHADER,
    fragment_source: TERRAIN_FRAGMENT_SHADER,
    attributes: &TERRAIN_ATTRIBUTE_BINDINGS,
    uniforms: &[
        TERRAIN_MVP_UNIFORM,
        TERRAIN_CHUNK_OFFSET_UNIFORM,
        TERRAIN_ATLAS_UNIFORM,
    ],
};

pub const DROPPED_ITEM_PROGRAM_CONTRACT: ShaderProgramContract = ShaderProgramContract {
    vertex_source: DROPPED_ITEM_VERTEX_SHADER,
    fragment_source: DROPPED_ITEM_FRAGMENT_SHADER,
    attributes: &DROPPED_ITEM_ATTRIBUTE_BINDINGS,
    uniforms: &[
        TERRAIN_MVP_UNIFORM,
        TERRAIN_CHUNK_OFFSET_UNIFORM,
        DROPPED_ITEM_ATLAS_UNIFORM,
    ],
};

pub const VILLAGER_PROGRAM_CONTRACT: ShaderProgramContract = ShaderProgramContract {
    vertex_source: VILLAGER_MODEL_VERTEX_SHADER,
    fragment_source: VILLAGER_MODEL_FRAGMENT_SHADER,
    attributes: &VILLAGER_ATTRIBUTE_BINDINGS,
    uniforms: &[TERRAIN_MVP_UNIFORM],
};

fn has_glsl_declaration(source: &str, qualifier: &str, symbol: &str) -> bool {
    source.lines().any(|line| {
        let mut tokens = line.trim().trim_end_matches(';').split_whitespace();
        tokens.next() == Some(qualifier) && tokens.last() == Some(symbol)
    })
}

/// Validates the immutable built-in shader interface before asking GLES to link it.
pub fn validate_shader_program_contract(contract: &ShaderProgramContract) -> bool {
    if contract.vertex_source.is_empty()
        || contract.fragment_source.is_empty()
        || contract.attributes.is_empty()
        || contract.uniforms.is_empty()
    {
        return false;
    }
    for (index, binding) in contract.attributes.iter().enumerate() {
        if binding.name.is_empty()
            || !has_glsl_declaration(contract.vertex_source, "attribute", binding.name)
            || contract.attributes[index + 1..]
                .iter()
                .any(|other| other.name == binding.name || other.location == binding.location)
        {
            return false;
        }
    }
    contract
        .uniforms
        .iter()
        .enumerate()
        .all(|(index, uniform)| {
            !uniform.is_empty()
                && (has_glsl_declaration(contract.vertex_source, "uniform", uniform)
                    || has_glsl_declaration(contract.fragment_source, "uniform", uniform))
                && !contract.uniforms[index + 1..].contains(uniform)
        })
}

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
        // The packed blue color component carries combined sky/block
        // brightness for atlas-backed faces without growing the 10-byte ABI.
        gl_FragColor = vec4(sampleColor.rgb * vColor.b, 1.0);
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

    #[test]
    fn terrain_fragment_shader_multiplies_atlas_color_by_packed_brightness() {
        assert!(TERRAIN_FRAGMENT_SHADER.contains("sampleColor.rgb * vColor.b"));
        assert!(TERRAIN_FRAGMENT_SHADER.contains("if (sampleColor.a < 0.5) discard;"));
    }

    #[test]
    fn built_in_shader_program_contracts_have_unique_valid_bindings() {
        for contract in [
            &TERRAIN_PROGRAM_CONTRACT,
            &DROPPED_ITEM_PROGRAM_CONTRACT,
            &VILLAGER_PROGRAM_CONTRACT,
        ] {
            assert!(validate_shader_program_contract(contract));
            assert!(contract
                .attributes
                .iter()
                .all(|binding| binding.location < 8));
        }
        assert_eq!(TERRAIN_PROGRAM_CONTRACT.attributes.len(), 4);
        assert_eq!(DROPPED_ITEM_PROGRAM_CONTRACT.attributes.len(), 2);
        assert_eq!(VILLAGER_PROGRAM_CONTRACT.uniforms, &[TERRAIN_MVP_UNIFORM]);
    }

    #[test]
    fn shader_contract_rejects_duplicate_attribute_locations_and_missing_uniforms() {
        let duplicate = ShaderProgramContract {
            vertex_source: "attribute vec3 a; attribute vec3 b;",
            fragment_source: "void main() {}",
            attributes: &[
                ShaderAttributeBinding {
                    name: "a",
                    location: 0,
                },
                ShaderAttributeBinding {
                    name: "b",
                    location: 0,
                },
            ],
            uniforms: &["uMissing"],
        };
        assert!(!validate_shader_program_contract(&duplicate));
    }

    #[test]
    fn shader_contract_requires_actual_glsl_declarations() {
        let attribute_only_referenced = ShaderProgramContract {
            vertex_source: "varying vec3 aPosition; void main() {}",
            fragment_source: "uniform mat4 uMvp;",
            attributes: &[ShaderAttributeBinding {
                name: "aPosition",
                location: 0,
            }],
            uniforms: &["uMvp"],
        };
        assert!(!validate_shader_program_contract(
            &attribute_only_referenced
        ));

        let uniform_only_referenced = ShaderProgramContract {
            vertex_source: "attribute vec3 aPosition; varying mat4 uMvp;",
            fragment_source: "void main() {}",
            attributes: &[ShaderAttributeBinding {
                name: "aPosition",
                location: 0,
            }],
            uniforms: &["uMvp"],
        };
        assert!(!validate_shader_program_contract(
            &uniform_only_referenced
        ));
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
