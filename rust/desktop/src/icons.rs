use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;

pub struct IconStore {
    dir: Option<PathBuf>,
    cache: HashMap<(String, String, u32), Option<egui::TextureHandle>>,
    logo_cache: Option<Option<egui::TextureHandle>>,
}

fn find_icons_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..7 {
            let Some(d) = cur else { break };
            candidates.push(d.join("desktop/app/assets/icons"));
            candidates.push(d.join("app/assets/icons"));
            cur = d.parent().map(|p| p.to_path_buf());
        }
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../desktop/app/assets/icons"));
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/icons"));
    candidates.into_iter().find(|p| p.join("bell.svg").exists())
}

fn assets_dir() -> Option<PathBuf> {
    find_icons_dir().and_then(|p| p.parent().map(|p| p.to_path_buf()))
}

impl IconStore {
    pub fn new() -> Self {
        IconStore { dir: find_icons_dir(), cache: HashMap::new(), logo_cache: None }
    }

    pub fn texture(&mut self, ctx: &egui::Context, name: &str, color: egui::Color32, display_px: u32) -> Option<egui::TextureHandle> {
        let color_key = crate::theme::hex_color(color);
        let key = (name.to_string(), color_key.clone(), display_px);
        if let Some(v) = self.cache.get(&key) {
            return v.clone();
        }
        let result = self.load(ctx, name, &color_key, display_px);
        self.cache.insert(key, result.clone());
        result
    }

    fn load(&self, ctx: &egui::Context, name: &str, color_key: &str, display_px: u32) -> Option<egui::TextureHandle> {
        let dir = self.dir.as_ref()?;
        let path = dir.join(format!("{name}.svg"));
        let text = std::fs::read_to_string(&path).ok()?;
        let colored = text.replace("currentColor", color_key);
        let size_hint = egui::SizeHint::Height(display_px.max(1) * 2);
        let image = egui_extras::image::load_svg_bytes_with_size(colored.as_bytes(), size_hint, &resvg::usvg::Options::default()).ok()?;
        Some(ctx.load_texture(format!("icon-{name}-{color_key}-{display_px}"), image, egui::TextureOptions::default()))
    }

    pub fn logo(&mut self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        if let Some(cached) = &self.logo_cache {
            return cached.clone();
        }
        let result = (|| {
            let dir = assets_dir()?;
            let bytes = std::fs::read(dir.join("logo.png")).ok()?;
            let image = egui_extras::image::load_image_bytes(&bytes).ok()?;
            Some(ctx.load_texture("brand-logo", image, egui::TextureOptions::default()))
        })();
        self.logo_cache = Some(result.clone());
        result
    }

    pub fn show(&mut self, ui: &mut egui::Ui, name: &str, color: egui::Color32, size: f32) {
        let tex = self.texture(ui.ctx(), name, color, size.round() as u32);
        match tex {
            Some(t) => {
                ui.add(egui::Image::new((t.id(), egui::vec2(size, size))));
            }
            None => {
                ui.label("\u{25CF}");
            }
        }
    }
}
