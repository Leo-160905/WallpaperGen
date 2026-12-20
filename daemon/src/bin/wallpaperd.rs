use std::path::PathBuf;

use anyhow::{Context, Result, anyhow};
use image::{RgbaImage, imageops, imageops::FilterType};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm,
    output::{OutputHandler, OutputState},
    reexports::client::{
        Connection, QueueHandle,
        globals::registry_queue_init,
        protocol::{wl_output, wl_shm, wl_surface},
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};

/// Auf welcher Ebene die Fläche liegt. Falls du auf KDE nichts siehst,
/// probiere hier Layer::Bottom.
const LAYER: Layer = Layer::Background;
/// KWin leitet den Fenstertyp aus diesem Namen ab. "desktop" = echter Desktop-Hintergrund.
const NAMESPACE: &str = "desktop";


fn main() -> Result<()> {
    // --- 1. Bild laden -------------------------------------------------
    let path: PathBuf = std::env::args()
        .nth(1)
        .context("Aufruf: wallpaper_test <pfad-zum-bild>")?
        .into();

    let image = image::open(&path)
        .with_context(|| format!("Konnte Bild {} nicht laden", path.display()))?
        .to_rgba8();
    println!("Bild geladen: {}x{} Pixel", image.width(), image.height());

    // --- 2. Mit dem Wayland-Compositor (KWin) verbinden ----------------
    let conn = Connection::connect_to_env()
        .map_err(|e| anyhow!("Keine Wayland-Verbindung (läuft eine Wayland-Sitzung?): {e:?}"))?;
    let (globals, mut event_queue) =
        registry_queue_init(&conn).map_err(|e| anyhow!("Registry-Fehler: {e:?}"))?;
    let qh = event_queue.handle();

    let compositor =
        CompositorState::bind(&globals, &qh).map_err(|e| anyhow!("wl_compositor fehlt: {e:?}"))?;
    let layer_shell = LayerShell::bind(&globals, &qh)
        .map_err(|e| anyhow!("Der Compositor bietet kein wlr-layer-shell: {e:?}"))?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| anyhow!("wl_shm fehlt: {e:?}"))?;

    // --- 3. Layer-Surface anlegen --------------------------------------
    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, LAYER, Some(NAMESPACE), None);

    // An allen vier Rändern verankern + Größe 0x0 = "fülle den ganzen Monitor"
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_size(0, 0);
    // Nicht von anderen Fenstern verdrängen lassen, keine Tastatureingaben
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    // Leere Eingabe-Region: Klicks gehen an Plasma durch
    let region = Region::new(&compositor)
        .map_err(|e| anyhow!("Region konnte nicht erstellt werden: {e:?}"))?;
    layer.wl_surface().set_input_region(Some(region.wl_region()));
    // Erster Commit ohne Bild: der Compositor antwortet mit "configure"
    layer.commit();

    let pool = SlotPool::new(256 * 256 * 4, &shm).context("Konnte Speicherpool nicht anlegen")?;

    let mut state = Wallpaper {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool,
        layer,
        image,
        width: 0,
        height: 0,
        exit: false,
    };

    println!("Warte auf den Compositor ... (Ctrl+C beendet und entfernt den Hintergrund)");

    // --- 4. Ereignisschleife -------------------------------------------
    while !state.exit {
        event_queue.blocking_dispatch(&mut state)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------
// Zustand des Programms
// ---------------------------------------------------------------------

struct Wallpaper {
    registry_state: RegistryState,
    output_state: OutputState,
    shm: Shm,
    pool: SlotPool,
    layer: LayerSurface,
    image: RgbaImage,
    width: u32,
    height: u32,
    exit: bool,
}

impl Wallpaper {
    fn draw(&mut self) {
        let (w, h) = (self.width, self.height);
        println!("Zeichne {w}x{h}");

        // Bild so skalieren, dass es den Monitor ausfüllt (zuschneiden, kein Verzerren)
        let scaled = cover(&self.image, w, h);

        let stride = w as i32 * 4;
        let (buffer, canvas) = self
            .pool
            .create_buffer(w as i32, h as i32, stride, wl_shm::Format::Xrgb8888)
            .expect("Buffer konnte nicht erstellt werden");

        // Xrgb8888 liegt im Speicher als Bytes B, G, R, X
        for (dst, src) in canvas.chunks_exact_mut(4).zip(scaled.pixels()) {
            let [r, g, b, a] = src.0;
            let a = a as u16;
            dst[0] = ((b as u16 * a) / 255) as u8;
            dst[1] = ((g as u16 * a) / 255) as u8;
            dst[2] = ((r as u16 * a) / 255) as u8;
            dst[3] = 255;
        }

        let surface = self.layer.wl_surface();
        surface.damage_buffer(0, 0, w as i32, h as i32);
        buffer
            .attach_to(surface)
            .expect("Buffer anhängen fehlgeschlagen");
        self.layer.commit();
    }
}

/// Skaliert das Bild proportional, bis es w x h komplett abdeckt,
/// und schneidet den Überstand in der Mitte ab (wie "Fill" im Wallpaper-Menü).
fn cover(img: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    let (iw, ih) = img.dimensions();
    let scale = f64::max(w as f64 / iw as f64, h as f64 / ih as f64);
    let sw = ((iw as f64 * scale).ceil() as u32).max(w);
    let sh = ((ih as f64 * scale).ceil() as u32).max(h);

    let resized = imageops::resize(img, sw, sh, FilterType::Lanczos3);
    let x = (sw - w) / 2;
    let y = (sh - h) / 2;
    imageops::crop_imm(&resized, x, y, w, h).to_image()
}

// ---------------------------------------------------------------------
// Callbacks vom Compositor
// ---------------------------------------------------------------------

impl LayerShellHandler for Wallpaper {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        // Der Compositor sagt uns hier, wie groß unsere Fläche ist.
        let (w, h) = configure.new_size;
        if w == 0 || h == 0 {
            return;
        }
        self.width = w;
        self.height = h;
        self.draw();
    }
}

impl CompositorHandler for Wallpaper {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for Wallpaper {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for Wallpaper {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Wallpaper {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState];
}

// Diese Makros verdrahten unsere Handler mit der Wayland-Bibliothek.
delegate_compositor!(Wallpaper);
delegate_output!(Wallpaper);
delegate_shm!(Wallpaper);
delegate_layer!(Wallpaper);
delegate_registry!(Wallpaper);
