//! Context-bound GLES2 program operations implemented by the Rust renderer.
//!
//! Call these functions only on the Android thread that owns the current EGL
//! context. Android remains responsible for creating and managing that context.

use std::ffi::{c_void, CString};

const GL_VERTEX_SHADER: u32 = 0x8B31;
const GL_FRAGMENT_SHADER: u32 = 0x8B30;
const GL_COMPILE_STATUS: u32 = 0x8B81;
const GL_LINK_STATUS: u32 = 0x8B82;
const GL_ARRAY_BUFFER: u32 = 0x8892;
const GL_DYNAMIC_DRAW: u32 = 0x88E8;
const GL_NO_ERROR: u32 = 0;
const MAX_GL_ERROR_DRAINS: usize = 8;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_FLOAT: u32 = 0x1406;
const GL_UNSIGNED_SHORT: u32 = 0x1403;
const GL_TRIANGLES: u32 = 0x0004;
const GL_LINES: u32 = 0x0001;
const GL_LEQUAL: u32 = 0x0203;
const GL_LESS: u32 = 0x0201;
const GL_DEPTH_TEST: u32 = 0x0B71;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_DEPTH_BUFFER_BIT: u32 = 0x0100;
const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_TEXTURE0: u32 = 0x84C0;
const GL_RGBA: u32 = 0x1908;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_TEXTURE_WRAP_S: u32 = 0x2802;
const GL_TEXTURE_WRAP_T: u32 = 0x2803;
const GL_NEAREST: i32 = 0x2600;
const GL_CLAMP_TO_EDGE: i32 = 0x812F;

#[link(name = "GLESv2")]
extern "C" {
    fn glCreateShader(shader_type: u32) -> u32;
    fn glShaderSource(shader: u32, count: i32, strings: *const *const i8, lengths: *const i32);
    fn glCompileShader(shader: u32);
    fn glGetShaderiv(shader: u32, pname: u32, params: *mut i32);
    fn glDeleteShader(shader: u32);
    fn glCreateProgram() -> u32;
    fn glAttachShader(program: u32, shader: u32);
    fn glBindAttribLocation(program: u32, index: u32, name: *const i8);
    fn glLinkProgram(program: u32);
    fn glGetProgramiv(program: u32, pname: u32, params: *mut i32);
    fn glGetAttribLocation(program: u32, name: *const i8) -> i32;
    fn glGetUniformLocation(program: u32, name: *const i8) -> i32;
    fn glDeleteProgram(program: u32);
    fn glGenBuffers(count: i32, buffers: *mut u32);
    fn glBindBuffer(target: u32, buffer: u32);
    fn glBufferData(target: u32, size: isize, data: *const c_void, usage: u32);
    fn glBufferSubData(target: u32, offset: isize, size: isize, data: *const c_void);
    fn glDeleteBuffers(count: i32, buffers: *const u32);
    fn glGenTextures(count: i32, textures: *mut u32);
    fn glBindTexture(target: u32, texture: u32);
    fn glTexParameteri(target: u32, pname: u32, param: i32);
    fn glTexImage2D(
        target: u32,
        level: i32,
        internal_format: i32,
        width: i32,
        height: i32,
        border: i32,
        format: u32,
        value_type: u32,
        pixels: *const c_void,
    );
    fn glDeleteTextures(count: i32, textures: *const u32);
    fn glActiveTexture(texture: u32);
    fn glGetError() -> u32;
    fn glUseProgram(program: u32);
    fn glUniformMatrix4fv(location: i32, count: i32, transpose: u8, value: *const f32);
    fn glEnableVertexAttribArray(index: u32);
    fn glDisableVertexAttribArray(index: u32);
    fn glVertexAttrib1f(index: u32, value: f32);
    fn glVertexAttribPointer(
        index: u32,
        size: i32,
        value_type: u32,
        normalized: u8,
        stride: i32,
        pointer: *const c_void,
    );
    fn glUniform2f(location: i32, x: f32, y: f32);
    fn glUniform1i(location: i32, value: i32);
    fn glDrawArrays(mode: u32, first: i32, count: i32);
    fn glLineWidth(width: f32);
    fn glDepthFunc(function: u32);
    fn glClearColor(red: f32, green: f32, blue: f32, alpha: f32);
    fn glEnable(capability: u32);
    fn glViewport(x: i32, y: i32, width: i32, height: i32);
    fn glClear(mask: u32);
}


unsafe fn bind_shader_attributes(
    program: u32,
    bindings: &[super::shaders::ShaderAttributeBinding],
) -> bool {
    for binding in bindings {
        let Ok(name) = CString::new(binding.name) else {
            return false;
        };
        // SAFETY: program is a live GLES program and name remains valid for this call.
        unsafe { glBindAttribLocation(program, binding.location, name.as_ptr().cast::<i8>()) };
    }
    true
}

unsafe fn compile_shader(shader_type: u32, source: &str) -> Option<u32> {
    let source = CString::new(source).ok()?;
    // SAFETY: GLES calls are made only while the caller owns a current context.
    let shader = unsafe { glCreateShader(shader_type) };
    if shader == 0 {
        return None;
    }
    let source_strings = [source.as_ptr().cast::<i8>()];
    // SAFETY: source_ptr remains valid for the duration of glShaderSource.
    unsafe {
        glShaderSource(shader, 1, source_strings.as_ptr(), std::ptr::null());
        glCompileShader(shader);
    }
    let mut compiled = 0;
    // SAFETY: compiled points to a valid writable GLint.
    unsafe { glGetShaderiv(shader, GL_COMPILE_STATUS, &mut compiled) };
    if compiled != 1 {
        // SAFETY: shader is a live object created above.
        unsafe { glDeleteShader(shader) };
        return None;
    }
    Some(shader)
}

/// Compiles and links the built-in terrain program and returns
/// [program, position, color, UV, atlas tile, MVP, chunk offset, atlas sampler].
pub fn create_terrain_program() -> Option<[i32; 8]> {
    let contract = &super::shaders::TERRAIN_PROGRAM_CONTRACT;
    if !super::shaders::validate_shader_program_contract(contract) {
        return None;
    }
    // SAFETY: this API is called by JNI only from the active Android GLES thread.
    unsafe {
        let vertex = compile_shader(GL_VERTEX_SHADER, contract.vertex_source)?;
        let fragment =
            match compile_shader(GL_FRAGMENT_SHADER, contract.fragment_source) {
                Some(shader) => shader,
                None => {
                    glDeleteShader(vertex);
                    return None;
                }
            };

        let position_name = CString::new(super::shaders::TERRAIN_POSITION_ATTRIBUTE).ok()?;
        let color_name = CString::new(super::shaders::TERRAIN_COLOR_ATTRIBUTE).ok()?;
        let uv_name = CString::new(super::shaders::TERRAIN_UV_ATTRIBUTE).ok()?;
        let tile_name = CString::new(super::shaders::TERRAIN_ATLAS_TILE_ATTRIBUTE).ok()?;
        let matrix_name = CString::new(super::shaders::TERRAIN_MVP_UNIFORM).ok()?;
        let atlas_name = CString::new(super::shaders::TERRAIN_ATLAS_UNIFORM).ok()?;
        let chunk_offset_name = CString::new(super::shaders::TERRAIN_CHUNK_OFFSET_UNIFORM).ok()?;

        let program = glCreateProgram();
        if program == 0 {
            glDeleteShader(vertex);
            glDeleteShader(fragment);
            return None;
        }

        glAttachShader(program, vertex);
        glAttachShader(program, fragment);
        if !bind_shader_attributes(program, contract.attributes) {
            glDeleteProgram(program);
            glDeleteShader(vertex);
            glDeleteShader(fragment);
            return None;
        }
        glLinkProgram(program);
        glDeleteShader(vertex);
        glDeleteShader(fragment);

        let mut linked = 0;
        glGetProgramiv(program, GL_LINK_STATUS, &mut linked);
        if linked != 1 {
            glDeleteProgram(program);
            return None;
        }

        let position = glGetAttribLocation(program, position_name.as_ptr().cast::<i8>());
        let color = glGetAttribLocation(program, color_name.as_ptr().cast::<i8>());
        let uv = glGetAttribLocation(program, uv_name.as_ptr().cast::<i8>());
        let tile = glGetAttribLocation(program, tile_name.as_ptr().cast::<i8>());
        let matrix = glGetUniformLocation(program, matrix_name.as_ptr().cast::<i8>());
        let chunk_offset = glGetUniformLocation(program, chunk_offset_name.as_ptr().cast::<i8>());
        let atlas = glGetUniformLocation(program, atlas_name.as_ptr().cast::<i8>());
        if position < 0
            || color < 0
            || uv < 0
            || tile < 0
            || matrix < 0
            || chunk_offset < 0
            || atlas < 0
        {
            glDeleteProgram(program);
            return None;
        }

        Some([
            i32::try_from(program).ok()?,
            position,
            color,
            uv,
            tile,
            matrix,
            chunk_offset,
            atlas,
        ])
    }
}

/// Compiles the dedicated fixed-point dropped-item program on the active GLES thread.
pub fn create_dropped_item_program() -> Option<[i32; 6]> {
    let contract = &super::shaders::DROPPED_ITEM_PROGRAM_CONTRACT;
    if !super::shaders::validate_shader_program_contract(contract) {
        return None;
    }
    unsafe {
        let vertex = compile_shader(GL_VERTEX_SHADER, contract.vertex_source)?;
        let fragment = match compile_shader(
            GL_FRAGMENT_SHADER,
            contract.fragment_source,
        ) {
            Some(shader) => shader,
            None => {
                glDeleteShader(vertex);
                return None;
            }
        };
        let position_name = CString::new(super::shaders::TERRAIN_POSITION_ATTRIBUTE).ok()?;
        let uv_name = CString::new(super::shaders::DROPPED_ITEM_UV_ATTRIBUTE).ok()?;
        let matrix_name = CString::new(super::shaders::TERRAIN_MVP_UNIFORM).ok()?;
        let offset_name = CString::new(super::shaders::TERRAIN_CHUNK_OFFSET_UNIFORM).ok()?;
        let atlas_name = CString::new(super::shaders::DROPPED_ITEM_ATLAS_UNIFORM).ok()?;
        let program = glCreateProgram();
        if program == 0 {
            glDeleteShader(vertex);
            glDeleteShader(fragment);
            return None;
        }
        glAttachShader(program, vertex);
        glAttachShader(program, fragment);
        if !bind_shader_attributes(program, contract.attributes) {
            glDeleteProgram(program);
            glDeleteShader(vertex);
            glDeleteShader(fragment);
            return None;
        }
        glLinkProgram(program);
        glDeleteShader(vertex);
        glDeleteShader(fragment);

        let mut linked = 0;
        glGetProgramiv(program, GL_LINK_STATUS, &mut linked);
        if linked != 1 {
            glDeleteProgram(program);
            return None;
        }
        let position = glGetAttribLocation(program, position_name.as_ptr().cast::<i8>());
        let uv = glGetAttribLocation(program, uv_name.as_ptr().cast::<i8>());
        let matrix = glGetUniformLocation(program, matrix_name.as_ptr().cast::<i8>());
        let offset = glGetUniformLocation(program, offset_name.as_ptr().cast::<i8>());
        let atlas = glGetUniformLocation(program, atlas_name.as_ptr().cast::<i8>());
        if position < 0 || uv < 0 || matrix < 0 || offset < 0 || atlas < 0 {
            glDeleteProgram(program);
            return None;
        }
        Some([
            i32::try_from(program).ok()?,
            position,
            uv,
            matrix,
            offset,
            atlas,
        ])
    }
}

/// Compiles the solid-color villager model program on the active GLES thread.
pub fn create_villager_model_program() -> Option<[i32; 4]> {
    let contract = &super::shaders::VILLAGER_PROGRAM_CONTRACT;
    if !super::shaders::validate_shader_program_contract(contract) {
        return None;
    }
    unsafe {
        let vertex = compile_shader(GL_VERTEX_SHADER, contract.vertex_source)?;
        let fragment = match compile_shader(
            GL_FRAGMENT_SHADER,
            contract.fragment_source,
        ) {
            Some(shader) => shader,
            None => {
                glDeleteShader(vertex);
                return None;
            }
        };
        let position_name = CString::new(super::shaders::TERRAIN_POSITION_ATTRIBUTE).ok()?;
        let color_name = CString::new(super::shaders::TERRAIN_COLOR_ATTRIBUTE).ok()?;
        let matrix_name = CString::new(super::shaders::TERRAIN_MVP_UNIFORM).ok()?;
        let program = glCreateProgram();
        if program == 0 {
            glDeleteShader(vertex);
            glDeleteShader(fragment);
            return None;
        }
        glAttachShader(program, vertex);
        glAttachShader(program, fragment);
        if !bind_shader_attributes(program, contract.attributes) {
            glDeleteProgram(program);
            glDeleteShader(vertex);
            glDeleteShader(fragment);
            return None;
        }
        glLinkProgram(program);
        glDeleteShader(vertex);
        glDeleteShader(fragment);
        let mut linked = 0;
        glGetProgramiv(program, GL_LINK_STATUS, &mut linked);
        if linked != 1 {
            glDeleteProgram(program);
            return None;
        }
        let position = glGetAttribLocation(program, position_name.as_ptr().cast::<i8>());
        let color = glGetAttribLocation(program, color_name.as_ptr().cast::<i8>());
        let matrix = glGetUniformLocation(program, matrix_name.as_ptr().cast::<i8>());
        if position < 0 || color < 0 || matrix < 0 {
            glDeleteProgram(program);
            return None;
        }
        Some([i32::try_from(program).ok()?, position, color, matrix])
    }
}

/// Draws world-space villager model vertices from an interleaved XYZ/RGBA8 buffer.
pub fn draw_villager_models(
    program: i32,
    position_location: i32,
    color_location: i32,
    matrix_location: i32,
    matrix: &[f32; 16],
    vertex_buffer: i32,
    vertex_count: usize,
) -> Option<usize> {
    if program <= 0
        || position_location < 0
        || color_location < 0
        || matrix_location < 0
        || vertex_buffer <= 0
        || vertex_count == 0
        || vertex_count > crate::MAX_VILLAGER_MODEL_BATCH_VERTICES
        || vertex_count % 3 != 0
        || matrix.iter().any(|value| !value.is_finite())
        || !clear_gl_errors()
    {
        return None;
    }
    unsafe {
        glUseProgram(program as u32);
        glUniformMatrix4fv(matrix_location, 1, 0, matrix.as_ptr());
        glBindBuffer(GL_ARRAY_BUFFER, vertex_buffer as u32);
        glEnableVertexAttribArray(position_location as u32);
        glEnableVertexAttribArray(color_location as u32);
        glVertexAttribPointer(
            position_location as u32,
            3,
            GL_FLOAT,
            0,
            crate::VILLAGER_MODEL_VERTEX_STRIDE as i32,
            std::ptr::null(),
        );
        glVertexAttribPointer(
            color_location as u32,
            4,
            GL_UNSIGNED_BYTE,
            1,
            crate::VILLAGER_MODEL_VERTEX_STRIDE as i32,
            (3 * std::mem::size_of::<f32>()) as *const c_void,
        );
        glDrawArrays(GL_TRIANGLES, 0, vertex_count as i32);
        let draw_ok = glGetError() == GL_NO_ERROR;
        glDisableVertexAttribArray(position_location as u32);
        glDisableVertexAttribArray(color_location as u32);
        glBindBuffer(GL_ARRAY_BUFFER, 0);
        glUseProgram(0);
        let cleanup_ok = glGetError() == GL_NO_ERROR;
        (draw_ok && cleanup_ok).then_some(1)
    }
}

/// Uploads the fixed 256x256 RGBA8 atlas with nearest-neighbor sampling.
pub fn create_item_atlas_texture(pixels: *const c_void, byte_len: usize) -> Option<i32> {
    const EXPECTED_BYTES: usize = 256 * 256 * 4;
    if pixels.is_null() || byte_len != EXPECTED_BYTES || !clear_gl_errors() {
        return None;
    }
    unsafe {
        let mut texture = 0_u32;
        glGenTextures(1, &mut texture);
        if texture == 0 || glGetError() != GL_NO_ERROR {
            if texture != 0 {
                glDeleteTextures(1, &texture);
            }
            return None;
        }
        glActiveTexture(GL_TEXTURE0);
        glBindTexture(GL_TEXTURE_2D, texture);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
        glTexImage2D(
            GL_TEXTURE_2D,
            0,
            GL_RGBA as i32,
            256,
            256,
            0,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            pixels,
        );
        let uploaded = glGetError() == GL_NO_ERROR;
        glBindTexture(GL_TEXTURE_2D, 0);
        if !uploaded || glGetError() != GL_NO_ERROR {
            glDeleteTextures(1, &texture);
            return None;
        }
        i32::try_from(texture).ok()
    }
}

/// Deletes an atlas texture on its owning GLES context thread.
pub fn delete_item_atlas_texture(texture: i32) -> bool {
    if texture <= 0 {
        return false;
    }
    unsafe {
        let name = texture as u32;
        glDeleteTextures(1, &name);
        glGetError() == GL_NO_ERROR
    }
}

/// Deletes a linked terrain program on the current GLES context thread.
pub fn delete_terrain_program(program: i32) -> bool {
    if program <= 0 {
        return false;
    }
    // SAFETY: the caller supplies a program created by this renderer and
    // invokes deletion on the thread owning its current GLES context.
    unsafe { glDeleteProgram(program as u32) };
    true
}

/// Generates and allocates one dynamic array buffer. If allocation fails after
/// generation, the returned name is preserved so the caller can retire/delete it.
pub fn create_array_buffer(size: usize, data: Option<*const c_void>) -> (i32, bool) {
    if size == 0 || size > isize::MAX as usize {
        return (0, false);
    }
    // SAFETY: caller must own the active GLES context; data, when present,
    // points to a readable direct-buffer region of at least size bytes.
    unsafe {
        let mut buffer = 0_u32;
        glGenBuffers(1, &mut buffer);
        let generation_error = glGetError();
        if buffer == 0 {
            return (0, false);
        }
        if generation_error != GL_NO_ERROR {
            return (buffer as i32, false);
        }

        glBindBuffer(GL_ARRAY_BUFFER, buffer);
        let bind_error = glGetError();
        if bind_error == GL_NO_ERROR {
            glBufferData(
                GL_ARRAY_BUFFER,
                size as isize,
                data.unwrap_or(std::ptr::null()),
                GL_DYNAMIC_DRAW,
            );
        }
        let allocation_error = glGetError();
        glBindBuffer(GL_ARRAY_BUFFER, 0);
        let unbind_error = glGetError();
        (
            buffer as i32,
            bind_error == GL_NO_ERROR
                && allocation_error == GL_NO_ERROR
                && unbind_error == GL_NO_ERROR,
        )
    }
}

/// Replaces the contents of an existing array buffer with a direct-buffer slice.
pub fn update_array_buffer_sub_data(buffer: i32, data: *const c_void, size: usize) -> bool {
    if buffer <= 0 || size == 0 || size > isize::MAX as usize || data.is_null() {
        return false;
    }
    // SAFETY: caller owns the active context and supplies a readable data slice.
    unsafe {
        glBindBuffer(GL_ARRAY_BUFFER, buffer as u32);
        let bind_error = glGetError();
        if bind_error == GL_NO_ERROR {
            glBufferSubData(GL_ARRAY_BUFFER, 0, size as isize, data);
        }
        let update_error = glGetError();
        glBindBuffer(GL_ARRAY_BUFFER, 0);
        let unbind_error = glGetError();
        bind_error == GL_NO_ERROR && update_error == GL_NO_ERROR && unbind_error == GL_NO_ERROR
    }
}

/// Deletes one or more buffer names and reports the GLES error state.
pub fn delete_array_buffers(buffers: &[i32]) -> bool {
    if buffers.is_empty() {
        return true;
    }
    if buffers.iter().any(|buffer| *buffer <= 0) {
        return false;
    }
    let Ok(count) = i32::try_from(buffers.len()) else {
        return false;
    };
    let names: Vec<u32> = buffers.iter().map(|buffer| *buffer as u32).collect();
    // SAFETY: caller owns the active context; names is a valid contiguous array.
    unsafe {
        glDeleteBuffers(count, names.as_ptr());
        glGetError() == GL_NO_ERROR
    }
}

/// Drains a bounded number of stale GLES errors before a new operation.
pub fn clear_gl_errors() -> bool {
    // SAFETY: glGetError is valid only with the active GLES context.
    unsafe {
        for _ in 0..MAX_GL_ERROR_DRAINS {
            if glGetError() == GL_NO_ERROR {
                return true;
            }
        }
    }
    false
}

/// Executes a Rust-planned terrain draw list and optional target outline.
/// All calls must run on the thread owning the current GLES context.
#[allow(clippy::too_many_arguments)]
pub fn draw_terrain_commands(
    program: i32,
    position_location: i32,
    color_location: i32,
    uv_location: i32,
    atlas_tile_location: i32,
    matrix_location: i32,
    chunk_offset_location: i32,
    sampler_location: i32,
    atlas_texture: i32,
    matrix: &[f32; 16],
    commands: &[u8],
    count: usize,
    outline_buffer: i32,
    target: Option<[i32; 3]>,
) -> Option<usize> {
    use crate::{
        build_target_outline, GLES_DRAW_RECORD_BYTES, PACKED_COLOR_COMPONENTS, PACKED_COLOR_OFFSET,
        PACKED_POSITION_COMPONENTS, PACKED_POSITION_OFFSET, PACKED_VERTEX_STRIDE,
    };

    if program <= 0
        || position_location < 0
        || color_location < 0
        || uv_location < 0
        || atlas_tile_location < 0
        || matrix_location < 0
        || chunk_offset_location < 0
        || sampler_location < 0
        || atlas_texture <= 0
        || count > crate::MAX_GPU_RESIDENT_CHUNKS
        || commands.len() < count.checked_mul(GLES_DRAW_RECORD_BYTES)?
        || matrix.iter().any(|value| !value.is_finite())
    {
        return None;
    }

    // SAFETY: JNI validates the command slice and invokes this function only
    // while the Android thread owns the active GLES context.
    unsafe {
        glUseProgram(program as u32);
        glUniformMatrix4fv(matrix_location, 1, 0, matrix.as_ptr());
        glActiveTexture(GL_TEXTURE0);
        glBindTexture(GL_TEXTURE_2D, atlas_texture as u32);
        glUniform1i(sampler_location, 0);
        glBindBuffer(GL_ARRAY_BUFFER, 0);
        glEnableVertexAttribArray(position_location as u32);
        glEnableVertexAttribArray(color_location as u32);
        glEnableVertexAttribArray(uv_location as u32);
        glEnableVertexAttribArray(atlas_tile_location as u32);

        for record in
            commands[..count * GLES_DRAW_RECORD_BYTES].chunks_exact(GLES_DRAW_RECORD_BYTES)
        {
            let chunk_x = i32::from_ne_bytes(record[0..4].try_into().ok()?);
            let chunk_z = i32::from_ne_bytes(record[4..8].try_into().ok()?);
            let buffer = i32::from_ne_bytes(record[8..12].try_into().ok()?);
            let vertex_count = i32::from_ne_bytes(record[12..16].try_into().ok()?);
            if buffer <= 0 || vertex_count <= 0 {
                glDisableVertexAttribArray(position_location as u32);
                glDisableVertexAttribArray(color_location as u32);
                glDisableVertexAttribArray(uv_location as u32);
                glDisableVertexAttribArray(atlas_tile_location as u32);
                glBindBuffer(GL_ARRAY_BUFFER, 0);
                return None;
            }

            glBindBuffer(GL_ARRAY_BUFFER, buffer as u32);
            glVertexAttribPointer(
                position_location as u32,
                PACKED_POSITION_COMPONENTS as i32,
                GL_UNSIGNED_SHORT,
                0,
                PACKED_VERTEX_STRIDE as i32,
                PACKED_POSITION_OFFSET as *const c_void,
            );
            glVertexAttribPointer(
                color_location as u32,
                PACKED_COLOR_COMPONENTS as i32,
                GL_UNSIGNED_BYTE,
                1,
                PACKED_VERTEX_STRIDE as i32,
                PACKED_COLOR_OFFSET as *const c_void,
            );
            glVertexAttribPointer(
                uv_location as u32,
                2,
                GL_UNSIGNED_BYTE,
                0,
                PACKED_VERTEX_STRIDE as i32,
                PACKED_COLOR_OFFSET as *const c_void,
            );
            glVertexAttribPointer(
                atlas_tile_location as u32,
                1,
                GL_UNSIGNED_BYTE,
                0,
                PACKED_VERTEX_STRIDE as i32,
                crate::PACKED_ATLAS_TILE_OFFSET as *const c_void,
            );
            glUniform2f(chunk_offset_location, chunk_x as f32, chunk_z as f32);
            glDrawArrays(GL_TRIANGLES, 0, vertex_count);
        }

        let mut draw_calls = count;
        if let (Some([block_x, block_y, block_z]), true) = (target, outline_buffer > 0) {
            if let Some(outline) = build_target_outline(block_x, block_y, block_z) {
                if update_array_buffer_sub_data(
                    outline_buffer,
                    outline.vertices.as_ptr().cast::<c_void>(),
                    outline.vertices.len(),
                ) {
                    glBindBuffer(GL_ARRAY_BUFFER, outline_buffer as u32);
                    glVertexAttribPointer(
                        position_location as u32,
                        PACKED_POSITION_COMPONENTS as i32,
                        GL_UNSIGNED_SHORT,
                        0,
                        PACKED_VERTEX_STRIDE as i32,
                        PACKED_POSITION_OFFSET as *const c_void,
                    );
                    glVertexAttribPointer(
                        color_location as u32,
                        PACKED_COLOR_COMPONENTS as i32,
                        GL_UNSIGNED_BYTE,
                        1,
                        PACKED_VERTEX_STRIDE as i32,
                        PACKED_COLOR_OFFSET as *const c_void,
                    );
                    glDisableVertexAttribArray(atlas_tile_location as u32);
                    glVertexAttrib1f(atlas_tile_location as u32, 255.0);
                    glUniform2f(
                        chunk_offset_location,
                        outline.chunk_x as f32,
                        outline.chunk_z as f32,
                    );
                    glLineWidth(crate::target_outline::TARGET_OUTLINE_LINE_WIDTH);
                    match crate::target_outline::TARGET_OUTLINE_DEPTH_POLICY {
                        crate::target_outline::TargetOutlineDepthPolicy::LessOrEqual => {
                            glDepthFunc(GL_LEQUAL);
                        }
                    }
                    glDrawArrays(
                        GL_LINES,
                        0,
                        crate::target_outline::TARGET_OUTLINE_VERTEX_COUNT as i32,
                    );
                    if crate::target_outline::TARGET_OUTLINE_RESTORE_DEPTH_LESS {
                        glDepthFunc(GL_LESS);
                    }
                    draw_calls += 1;
                }
            }
        }

        glDisableVertexAttribArray(position_location as u32);
        glDisableVertexAttribArray(color_location as u32);
        glDisableVertexAttribArray(uv_location as u32);
        glDisableVertexAttribArray(atlas_tile_location as u32);
        glBindBuffer(GL_ARRAY_BUFFER, 0);
        Some(draw_calls)
    }
}

/// Draws the renderer-owned item vertex buffer using bounded per-chunk ranges.
/// Each native-endian 12-byte range is [chunk_x, chunk_z, first_vertex, vertex_count].
pub fn draw_dropped_item_ranges(
    program: i32,
    position_location: i32,
    uv_location: i32,
    matrix_location: i32,
    chunk_offset_location: i32,
    sampler_location: i32,
    atlas_texture: i32,
    matrix: &[f32; 16],
    vertex_buffer: i32,
    vertex_count: usize,
    ranges: &[u8],
    range_count: usize,
) -> Option<usize> {
    const RANGE_BYTES: usize = 12;
    if program <= 0
        || position_location < 0
        || uv_location < 0
        || matrix_location < 0
        || chunk_offset_location < 0
        || sampler_location < 0
        || atlas_texture <= 0
        || vertex_buffer <= 0
        || vertex_count > crate::MAX_DROPPED_ITEM_VERTICES
        || range_count > crate::MAX_DROPPED_ITEM_RECORDS
        || ranges.len() < range_count.checked_mul(RANGE_BYTES)?
        || matrix.iter().any(|value| !value.is_finite())
    {
        return None;
    }

    let mut previous_end = 0usize;
    for record in ranges[..range_count * RANGE_BYTES].chunks_exact(RANGE_BYTES) {
        let first = usize::from(u16::from_ne_bytes(record[8..10].try_into().ok()?));
        let count = usize::from(u16::from_ne_bytes(record[10..12].try_into().ok()?));
        if count == 0
            || count % crate::DROPPED_ITEM_VERTICES_PER_STACK != 0
            || first < previous_end
            || first.checked_add(count)? > vertex_count
        {
            return None;
        }
        previous_end = first + count;
    }

    unsafe {
        glUseProgram(program as u32);
        glUniformMatrix4fv(matrix_location, 1, 0, matrix.as_ptr());
        glUniform1i(sampler_location, 0);
        glActiveTexture(GL_TEXTURE0);
        glBindTexture(GL_TEXTURE_2D, atlas_texture as u32);
        glBindBuffer(GL_ARRAY_BUFFER, vertex_buffer as u32);
        glEnableVertexAttribArray(position_location as u32);
        glEnableVertexAttribArray(uv_location as u32);
        glVertexAttribPointer(
            position_location as u32,
            crate::PACKED_POSITION_COMPONENTS as i32,
            GL_UNSIGNED_SHORT,
            0,
            crate::PACKED_VERTEX_STRIDE as i32,
            crate::PACKED_POSITION_OFFSET as *const c_void,
        );
        glVertexAttribPointer(
            uv_location as u32,
            crate::DROPPED_ITEM_UV_COMPONENTS as i32,
            GL_UNSIGNED_SHORT,
            1,
            crate::PACKED_VERTEX_STRIDE as i32,
            crate::DROPPED_ITEM_UV_OFFSET as *const c_void,
        );
        for record in ranges[..range_count * RANGE_BYTES].chunks_exact(RANGE_BYTES) {
            let chunk_x = i32::from_ne_bytes(record[0..4].try_into().ok()?);
            let chunk_z = i32::from_ne_bytes(record[4..8].try_into().ok()?);
            let first = i32::from(u16::from_ne_bytes(record[8..10].try_into().ok()?));
            let count = i32::from(u16::from_ne_bytes(record[10..12].try_into().ok()?));
            glUniform2f(chunk_offset_location, chunk_x as f32, chunk_z as f32);
            glDrawArrays(GL_TRIANGLES, first, count);
        }
        glDisableVertexAttribArray(position_location as u32);
        glDisableVertexAttribArray(uv_location as u32);
        glBindBuffer(GL_ARRAY_BUFFER, 0);
        glBindTexture(GL_TEXTURE_2D, 0);
    }
    Some(range_count)
}

/// Initializes the fixed GLES state required by the Rust terrain renderer.
pub fn initialize_context() {
    // SAFETY: called by JNI only after Android has made the EGL context current.
    unsafe {
        glClearColor(0.04, 0.06, 0.10, 1.0);
        glEnable(GL_DEPTH_TEST);
    }
}

/// Updates the GLES viewport for a valid Android surface size.
pub fn resize_viewport(width: i32, height: i32) -> bool {
    if width <= 0 || height <= 0 {
        return false;
    }
    // SAFETY: called by JNI on the current GLES context thread.
    unsafe { glViewport(0, 0, width, height) };
    true
}

/// Clears the color and depth targets at the beginning of a rendered frame.
pub fn clear_frame() {
    // SAFETY: called by JNI on the current GLES context thread.
    unsafe { glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT) };
}
