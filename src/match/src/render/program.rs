use super::surface::Surface;
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::JsValue;
use web_sys::{WebGl2RenderingContext as Gl, WebGlProgram, WebGlShader, WebGlUniformLocation};
use web_time::Instant;

#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub label: &'a str,
    pub vertex: &'a str,
    pub fragment: &'a str,
}

pub struct Program {
    gl: Gl,
    object: WebGlProgram,
    uniforms: RefCell<HashMap<String, WebGlUniformLocation>>,
}

impl Program {
    pub fn bind(&self) {
        self.gl.use_program(Some(&self.object));
    }

    pub fn uniform(&self, name: &str) -> Result<WebGlUniformLocation, JsValue> {
        if let Some(location) = self.uniforms.borrow().get(name) {
            return Ok(location.clone());
        }
        let location = self
            .gl
            .get_uniform_location(&self.object, name)
            .ok_or_else(|| format!("Missing active uniform {name}"))?;
        self.uniforms
            .borrow_mut()
            .insert(name.to_owned(), location.clone());
        Ok(location)
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        self.gl.delete_program(Some(&self.object));
    }
}

struct Shader {
    gl: Gl,
    object: WebGlShader,
}

impl Shader {
    fn compile(gl: &Gl, kind: u32, source: &str) -> Result<Self, JsValue> {
        let object = gl
            .create_shader(kind)
            .ok_or("Could not allocate replay shader")?;
        gl.shader_source(&object, source);
        gl.compile_shader(&object);
        Ok(Self {
            gl: gl.clone(),
            object,
        })
    }

    fn log(&self) -> String {
        self.gl
            .get_shader_info_log(&self.object)
            .unwrap_or_default()
    }
}

impl Drop for Shader {
    fn drop(&mut self) {
        self.gl.delete_shader(Some(&self.object));
    }
}

/// A queued link. Dropping the job cancels it, including a partially created
/// program. No compile-status query runs before the driver signals completion.
pub struct Link {
    label: String,
    started: Instant,
    parallel: bool,
    vertex: Shader,
    fragment: Shader,
    program: Option<Program>,
}

impl Link {
    const COMPLETION_STATUS_KHR: u32 = 0x91B1;

    pub fn start(surface: &Surface, source: Source<'_>) -> Result<Self, JsValue> {
        let started = Instant::now();
        let gl = &surface.gl;
        let vertex = Shader::compile(gl, Gl::VERTEX_SHADER, source.vertex)?;
        let fragment = Shader::compile(gl, Gl::FRAGMENT_SHADER, source.fragment)?;
        let object = gl
            .create_program()
            .ok_or("Could not allocate replay program")?;
        gl.attach_shader(&object, &vertex.object);
        gl.attach_shader(&object, &fragment.object);
        gl.link_program(&object);
        Ok(Self {
            label: source.label.to_owned(),
            started,
            parallel: surface.parallel,
            vertex,
            fragment,
            program: Some(Program {
                gl: gl.clone(),
                object,
                uniforms: RefCell::default(),
            }),
        })
    }

    pub(crate) fn report(&self) -> String {
        format!(
            "match viewer - linked {} in {:.1} ms ({})",
            self.label,
            self.started.elapsed().as_secs_f32() * 1000.,
            if self.parallel { "parallel" } else { "serial" }
        )
    }

    pub fn poll(&mut self) -> Result<Option<Program>, JsValue> {
        let program = self.program.as_ref().ok_or("Link job already completed")?;
        let gl = &program.gl;
        if gl.is_context_lost() {
            return Err("WebGL2 context lost during shader preparation".into());
        }
        let query = |property| {
            gl.get_program_parameter(&program.object, property)
                .as_bool()
        };
        if self.parallel && query(Self::COMPLETION_STATUS_KHR) == Some(false) {
            return Ok(None);
        }
        if query(Gl::LINK_STATUS) != Some(true) {
            let log = gl.get_program_info_log(&program.object).unwrap_or_default();
            return Err(format!(
                "Could not link {}\n{}\n{}\n{}",
                self.label,
                log,
                self.vertex.log(),
                self.fragment.log()
            )
            .into());
        }
        gl.detach_shader(&program.object, &self.vertex.object);
        gl.detach_shader(&program.object, &self.fragment.object);
        Ok(self.program.take())
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // ANGLE may still be polling an active link. Retire that query
        // before deleting its program to avoid a later INVALID_VALUE on
        // the next user's draw. Successful links have moved out already.
        if self.parallel
            && let Some(program) = &self.program
            && !program.gl.is_context_lost()
        {
            program
                .gl
                .get_program_parameter(&program.object, Gl::LINK_STATUS);
        }
    }
}
