//! Context-bound GLES2 program operations implemented by the Rust renderer.
//!
//! Call these functions only on the Android thread that owns the current EGL
//! context. Android remains responsible for creating and managing that context.

use std::ffi::CString;

const GL_VERTEX_SHADER: u32 = 0x8B31;
const GL_FRAGMENT_SHADER: u32 = 0x8B30;
const GL_COMPILE_STATUS: u32 = 0x8B81;
const GL_LINK_STATUS: u32 = 0x8B82;

#[link(name = "GLESv2")]
extern "C" {
    fn glCreateShader(shader_type: u32) -> u32;
    fn glShaderSource(
        shader: u32,
        count: i32,
        strings: *const *const i8,
        lengths: *const i32,
    );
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
        let fragment = match compile_shader(
            GL_FRAGMENT_SHADER,
            super::shaders::TERRAIN_FRAGMENT_SHADER,
        ) {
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
