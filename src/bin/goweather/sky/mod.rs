//! Background of the window that shows the weather.

mod scenes;

use std::cell::{Cell, RefCell};
use std::ffi::{CString, c_char, c_void};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use glow::HasContext;
use goweather::conditions::Condition;
use gtk::{gdk, glib};

use scenes::Scene;

/// Clouds are the costly part. They have no sharp edges and move half a pixel in the
/// time below, so they are drawn smaller and less often than the rest.
const CLOUD_SCALE: i32 = 3;
const CLOUD_SECONDS: f64 = 0.12;
/// Moment shown when nothing moves, and the start of the motion.
const START: f64 = 20.0;
/// Keeps the numbers in the shader small enough to be exact.
const PERIOD: f64 = 3600.0;
/// Marks the widgets over the picture, see style.css.
const CSS_CLASS: &str = "scene";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub condition: Condition,
    pub is_day: bool,
    /// 0 is a new moon, 0.5 a full moon.
    pub moon_phase: f64,
    pub latitude: f64,
}

pub struct Sky {
    /// The picture with the content over it.
    pub widget: gtk::Overlay,
    area: gtk::GLArea,
    content: gtk::Widget,
    /// The part of the content with the forecast.
    forecast: gtk::Widget,
    window: RefCell<glib::WeakRef<gtk::Window>>,
    view: Cell<Option<View>>,
    painter: RefCell<Option<Painter>>,
    /// OpenGL does not work here; the gradient of the window stays.
    broken: Cell<bool>,
    clock: Cell<f64>,
    timer: RefCell<Option<glib::SourceId>>,
}

impl Sky {
    pub fn new(content: &impl IsA<gtk::Widget>, forecast: &impl IsA<gtk::Widget>) -> Rc<Sky> {
        let area = gtk::GLArea::builder().auto_render(false).visible(false).build();
        let widget = gtk::Overlay::builder().child(&area).build();
        widget.add_overlay(content);
        widget.set_measure_overlay(content, true);
        let sky = Rc::new(Sky {
            widget,
            area,
            content: content.clone().upcast(),
            forecast: forecast.clone().upcast(),
            window: RefCell::default(),
            view: Cell::new(None),
            painter: RefCell::default(),
            broken: Cell::new(false),
            clock: Cell::new(START),
            timer: RefCell::default(),
        });
        let weak = Rc::downgrade(&sky);
        sky.area.connect_realize(move |_| {
            if let Some(sky) = weak.upgrade() {
                sky.prepare();
            }
        });
        let weak = Rc::downgrade(&sky);
        sky.area.connect_unrealize(move |area| {
            if let Some(sky) = weak.upgrade() {
                area.make_current();
                if let Some(painter) = sky.painter.take() {
                    painter.delete();
                }
            }
        });
        let weak = Rc::downgrade(&sky);
        sky.area.connect_render(move |area, _| {
            if let Some(sky) = weak.upgrade()
                && let Some(painter) = &*sky.painter.borrow()
                && let Some(view) = sky.view.get()
            {
                let dark = adw::StyleManager::default().is_dark();
                let still = !sky.can_move();
                let size = (area.width(), area.height());
                let middle = sky.forecast_middle();
                painter.paint(size, middle, &view, dark, sky.clock.get(), still);
            }
            glib::Propagation::Stop
        });
        sky.area.connect_resize(|area, _, _| area.queue_render());
        for signal in ["map", "unmap"] {
            let weak = Rc::downgrade(&sky);
            sky.area.connect_local(signal, true, move |_| {
                if let Some(sky) = weak.upgrade() {
                    sky.update_motion();
                }
                None
            });
        }
        let weak = Rc::downgrade(&sky);
        adw::StyleManager::default().connect_dark_notify(move |_| {
            if let Some(sky) = weak.upgrade() {
                sky.area.queue_render();
            }
        });
        if let Some(settings) = gtk::Settings::default() {
            let weak = Rc::downgrade(&sky);
            settings.connect_gtk_enable_animations_notify(move |_| {
                if let Some(sky) = weak.upgrade() {
                    sky.update_motion();
                    sky.area.queue_render();
                }
            });
        }
        sky
    }

    /// The picture moves only while this window is the active one.
    pub fn follow(self: &Rc<Self>, window: &impl IsA<gtk::Window>) {
        self.window.replace(window.upcast_ref::<gtk::Window>().downgrade());
        let weak = Rc::downgrade(self);
        window.connect_is_active_notify(move |_| {
            if let Some(sky) = weak.upgrade() {
                sky.update_motion();
            }
        });
    }

    pub fn show(self: &Rc<Self>, view: Option<View>) {
        let previous = self.view.replace(view);
        let shown = view.is_some() && !self.broken.get();
        // Realizing the area may find out that OpenGL does not work.
        self.set_shown(shown);
        if previous != view {
            self.stop();
            self.area.queue_render();
        }
        self.update_motion();
    }

    fn set_shown(&self, shown: bool) {
        if shown {
            self.content.add_css_class(CSS_CLASS);
        } else {
            self.content.remove_css_class(CSS_CLASS);
        }
        self.area.set_visible(shown);
    }

    /// Where the text of the forecast is centred, from the left edge of the picture.
    fn forecast_middle(&self) -> f32 {
        self.forecast
            .compute_bounds(&self.area)
            .map_or(self.area.width() as f32 / 2.0, |b| b.x() + b.width() / 2.0)
    }

    fn prepare(self: &Rc<Self>) {
        self.area.make_current();
        let painter = match self.area.error() {
            Some(e) => Err(e.to_string()),
            None => Painter::new(self.area.api() == gdk::GLAPI::GLES),
        };
        match painter {
            Ok(painter) => {
                self.painter.replace(Some(painter));
            }
            Err(e) => {
                eprintln!("no picture of the weather, OpenGL does not work: {e}");
                self.broken.set(true);
                // Not from inside the realization of the same widget.
                let this = self.clone();
                glib::idle_add_local_once(move || this.set_shown(false));
            }
        }
    }

    fn can_move(&self) -> bool {
        let wanted = gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations());
        wanted && self.painter.borrow().as_ref().is_some_and(|p| !p.software)
    }

    fn stop(&self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
    }

    fn update_motion(self: &Rc<Self>) {
        let active = self.window.borrow().upgrade().is_some_and(|w| w.is_active());
        let Some(view) = self.view.get().filter(|_| active && self.area.is_mapped()) else {
            return self.stop();
        };
        if !self.can_move() {
            return self.stop();
        }
        if self.timer.borrow().is_some() {
            return;
        }
        let frame = 1000 / Scene::new(view.condition).frames_per_second();
        let weak = Rc::downgrade(self);
        let last = Cell::new(glib::monotonic_time());
        let timer = glib::timeout_add_local(Duration::from_millis(frame), move || {
            let Some(sky) = weak.upgrade() else { return glib::ControlFlow::Break };
            let now = glib::monotonic_time();
            let passed = (now - last.replace(now)) as f64 / 1e6;
            sky.clock.set((sky.clock.get() + passed.min(0.1)) % PERIOD);
            sky.area.queue_render();
            glib::ControlFlow::Continue
        });
        self.timer.replace(Some(timer));
    }
}

#[derive(Clone, Copy)]
struct Clouds {
    size: (i32, i32),
    view: View,
    dark: bool,
    time: f64,
}

impl Clouds {
    fn still_good(&self, now: &Clouds) -> bool {
        (self.size, self.view, self.dark) == (now.size, now.view, now.dark)
            && (0.0..CLOUD_SECONDS).contains(&(now.time - self.time))
    }
}

/// OpenGL objects. The context of the area must be current for every call.
struct Painter {
    gl: glow::Context,
    clouds: glow::Program,
    scene: glow::Program,
    vertices: glow::VertexArray,
    texture: glow::Texture,
    buffer: glow::Framebuffer,
    /// What the texture of the clouds shows now.
    drawn: Cell<Option<Clouds>>,
    /// Drawn by the processor: too slow to move.
    software: bool,
}

const VERTEX: &str = "out vec2 v;
void main() {
  vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  v = p;
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}";

fn load_gl() -> Result<glow::Context, String> {
    type GetProcAddress = unsafe extern "C" fn(*const c_char) -> *const c_void;
    // SAFETY: GTK draws through the same EGL library, which has this standard function.
    // The library is never unloaded, so the functions stay valid.
    unsafe {
        let egl = libloading::Library::new("libEGL.so.1").map_err(|e| e.to_string())?;
        let find: GetProcAddress = *egl.get(b"eglGetProcAddress\0").map_err(|e| e.to_string())?;
        std::mem::forget(egl);
        Ok(glow::Context::from_loader_function(|name| {
            CString::new(name).map_or(std::ptr::null(), |name| find(name.as_ptr()))
        }))
    }
}

fn program(gl: &glow::Context, es: bool, parts: &[&str]) -> Result<glow::Program, String> {
    let header = if es { "#version 300 es\nprecision highp float;\n" } else { "#version 150\n" };
    // SAFETY: plain OpenGL calls with a current context.
    unsafe {
        let program = gl.create_program()?;
        for (kind, source) in
            [(glow::VERTEX_SHADER, VERTEX.to_string()), (glow::FRAGMENT_SHADER, parts.concat())]
        {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, &format!("{header}{source}"));
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        gl.link_program(program);
        if gl.get_program_link_status(program) {
            Ok(program)
        } else {
            Err(gl.get_program_info_log(program))
        }
    }
}

impl Painter {
    fn new(es: bool) -> Result<Painter, String> {
        let gl = load_gl()?;
        let common = include_str!("common.glsl");
        let clouds = program(&gl, es, &[common, include_str!("clouds.glsl")])?;
        let scene = program(&gl, es, &[common, include_str!("scene.glsl")])?;
        // SAFETY: plain OpenGL calls with a current context.
        unsafe {
            let renderer = gl.get_parameter_string(glow::RENDERER).to_lowercase();
            let software = ["llvmpipe", "softpipe", "swrast", "software"]
                .iter()
                .any(|name| renderer.contains(name));
            let vertices = gl.create_vertex_array()?;
            let texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for (name, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
            }
            let buffer = gl.create_framebuffer()?;
            Ok(Painter {
                gl,
                clouds,
                scene,
                vertices,
                texture,
                buffer,
                drawn: Cell::new(None),
                software,
            })
        }
    }

    fn delete(self) {
        // SAFETY: plain OpenGL calls with a current context.
        unsafe {
            self.gl.delete_program(self.clouds);
            self.gl.delete_program(self.scene);
            self.gl.delete_vertex_array(self.vertices);
            self.gl.delete_texture(self.texture);
            self.gl.delete_framebuffer(self.buffer);
        }
    }

    /// Selects the program and sets what does not depend on the pass.
    fn start(&self, program: glow::Program, size: (f32, f32), view: &View, dark: bool, time: f64) {
        let gl = &self.gl;
        let scene = Scene::new(view.condition);
        let sky = scenes::colours(view.condition, view.is_day, dark);
        let [glow, streak, hill] = scenes::accents(view.is_day, dark);
        let moon = scenes::moon(view.moon_phase, view.latitude);
        let (sun_shown, moon_shown, stars) =
            if view.is_day { (scene.orb, 0.0, 0.0) } else { (0.0, scene.orb, scene.stars) };
        // SAFETY: plain OpenGL calls with a current context. Unknown names are ignored.
        unsafe {
            gl.use_program(Some(program));
            let at = |name| gl.get_uniform_location(program, name);
            for (name, value) in [
                ("T", time as f32),
                ("dark", f32::from(u8::from(dark))),
                ("cover", scene.cover),
                ("csize", scene.cloud_size),
                ("body", scene.cloud_body),
                ("stars", stars),
                ("rain", scene.rain),
                ("len", scene.drop_length),
                ("snow", scene.snow),
                ("fog", scene.fog),
                ("ice", scene.ice),
            ] {
                gl.uniform_1_f32(at(name).as_ref(), value);
            }
            for (name, colour) in [
                ("top", sky.top),
                ("bot", sky.bottom),
                ("lit", sky.lit),
                ("shade", sky.shade),
                ("glow", glow),
                ("streak", streak),
                ("hill", hill),
            ] {
                let part = |shift: u32| ((colour >> shift) & 0xff) as f32 / 255.0;
                gl.uniform_3_f32(at(name).as_ref(), part(16), part(8), part(0));
            }
            gl.uniform_2_f32(at("L").as_ref(), size.0, size.1);
            gl.uniform_2_f32(at("moon").as_ref(), moon.0, moon.1);
            gl.uniform_4_f32(at("orb").as_ref(), sun_shown, moon_shown, 0.87, 100.0);
        }
    }

    fn paint(
        &self,
        (width, height): (i32, i32),
        middle: f32,
        view: &View,
        dark: bool,
        time: f64,
        still: bool,
    ) {
        let gl = &self.gl;
        let scene = Scene::new(view.condition);
        let size = (width as f32, height as f32);
        // SAFETY: plain OpenGL calls with a current context.
        unsafe {
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
            gl.bind_vertex_array(Some(self.vertices));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            let clouds = Clouds { size: (width, height), view: *view, dark, time };
            if scene.cover > 0.0 && !self.drawn.get().is_some_and(|c| c.still_good(&clouds)) {
                self.drawn.set(Some(clouds));
                let target = gl.get_parameter_framebuffer(glow::FRAMEBUFFER_BINDING);
                let mut viewport = [0; 4];
                gl.get_parameter_i32_slice(glow::VIEWPORT, &mut viewport);
                let (w, h) = ((width / CLOUD_SCALE).max(1), (height / CLOUD_SCALE).max(1));
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    w,
                    h,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.buffer));
                gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::TEXTURE_2D,
                    Some(self.texture),
                    0,
                );
                gl.viewport(0, 0, w, h);
                self.start(self.clouds, size, view, dark, time);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                gl.bind_framebuffer(glow::FRAMEBUFFER, target);
                gl.viewport(viewport[0], viewport[1], viewport[2], viewport[3]);
            }
            self.start(self.scene, size, view, dark, time);
            let flash = match (scene.lightning, still) {
                (false, _) => 0.0,
                (true, true) => 0.9,
                (true, false) => scenes::flash(time),
            };
            gl.uniform_1_f32(gl.get_uniform_location(self.scene, "flash").as_ref(), flash);
            gl.uniform_1_f32(gl.get_uniform_location(self.scene, "middle").as_ref(), middle);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }
}
