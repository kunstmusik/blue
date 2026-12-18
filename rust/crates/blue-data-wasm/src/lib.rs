//! Portable Blue project and timing handles owned by the JS caller.
mod project;
use blue_data::time::TimeContext;
pub use project::{Project, TableNumbers};
use wasm_bindgen::prelude::*;

/// Read a standalone Blue resource with JSON ResourceSource metadata.
/// The detached result carries diagnostics, canonical XML and optional UDO text.
#[wasm_bindgen(js_name=readResourceXml)]
pub fn read_resource_xml(xml: &str, source: &str) -> Result<String, JsError> {
    let source = serde_json::from_str(source)?;
    let loaded = blue_data::project::read_resource_xml(xml, &source);
    Ok(serde_json::to_string(&loaded.snapshot())?)
}

/// Compile timing settings once. Call free() when the context is no longer needed.
#[wasm_bindgen]
pub struct TimingContext(TimeContext);

#[wasm_bindgen]
impl TimingContext {
    /// Accepts a JSON string encoding TimeSettings. Throws on invalid settings.
    #[wasm_bindgen(constructor)]
    pub fn new(settings: &str) -> Result<TimingContext, JsError> {
        let context = TimeContext::new(serde_json::from_str(settings)?).map_err(JsError::new)?;
        Ok(Self(context))
    }

    /// Formats an absolute beat as JSON with bbt, bbst and bbf tuples.
    #[wasm_bindgen(js_name=musicalPosition)]
    pub fn musical_position(&self, beats: f64) -> Result<String, JsError> {
        let position = self.0.musical_position(beats).map_err(JsError::new)?;
        Ok(serde_json::to_string(&position)?)
    }

    /// Accepts a JSON TimeInput and optional SMPTE rate. Returns JSON ResolvedTime.
    /// Invalid input throws without modifying or consuming this context.
    pub fn resolve(&self, input: &str, rate: Option<String>) -> Result<String, JsError> {
        let result = self
            .0
            .resolve(serde_json::from_str(input)?, rate.as_deref())
            .map_err(JsError::new)?;
        Ok(serde_json::to_string(&result)?)
    }
}

/// Round-trip a string across the JS ABI for opt-in bridge measurements.
#[wasm_bindgen(js_name = copyText)]
pub fn copy_text(input: String) -> String {
    input
}

/// WASM memory capacity in bytes. Allocator high water, not live object size.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = linearMemoryBytes)]
pub fn linear_memory_bytes() -> f64 {
    core::arch::wasm32::memory_size::<0>() as f64 * 65536.0
}
