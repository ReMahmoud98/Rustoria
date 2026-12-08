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
    fn glGetError() -> u32;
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
/// [program, position attribute, color attribute, MVP uniform, chunk-offset uniform].
///
/// Returns None for any allocation, compilation, link, or interface failure.
pub fn create_terrain_program() -> Option<[i32; 5]> {
    // SAFETY: this API is called by JNI only from the active Android GLES thread.
    unsafe {
        let vertex = compile_shader(GL_VERTEX_SHADER, super::shaders::TERRAIN_VERTEX_SHADER)?;
        let fragment =
            match compile_shader(GL_FRAGMENT_SHADER, super::shaders::TERRAIN_FRAGMENT_SHADER) {
                Some(shader) => shader,
                None => {
                    glDeleteShader(vertex);
                    return None;
                }
            };

        let position_name = CString::new("aPosition").ok()?;
        let color_name = CString::new("aColor").ok()?;
        let matrix_name = CString::new("uMvp").ok()?;
        let chunk_offset_name = CString::new("uChunkOffset").ok()?;

        let program = glCreateProgram();
        if program == 0 {
            glDeleteShader(vertex);
            glDeleteShader(fragment);
            return None;
        }

        glAttachShader(program, vertex);
        glAttachShader(program, fragment);
        glBindAttribLocation(program, 0, position_name.as_ptr().cast::<i8>());
        glBindAttribLocation(program, 1, color_name.as_ptr().cast::<i8>());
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
        let chunk_offset = glGetUniformLocation(program, chunk_offset_name.as_ptr().cast::<i8>());
        if position < 0 || color < 0 || matrix < 0 || chunk_offset < 0 {
            glDeleteProgram(program);
            return None;
        }

        Some([
            i32::try_from(program).ok()?,
            position,
            color,
            matrix,
            chunk_offset,
        ])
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
