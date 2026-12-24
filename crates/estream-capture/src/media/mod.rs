//! Cross-platform media sources: images and text.

pub mod browser;
pub mod image;
pub mod page_clock;
pub mod page_fields;
pub mod text;
pub mod text_vars;
pub mod upload;

use estream_engine::SourceRegistry;

pub fn register(registry: &mut SourceRegistry) {
    registry.register(browser::source_type());
    registry.register(image::source_type());
    registry.register(text::source_type());
}
