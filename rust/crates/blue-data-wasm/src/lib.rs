//! Portable Blue project and timing handles owned by the JS caller.
mod project;
use blue_data::{project::OpcodeDefinition, time::TimeContext};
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

/// Parse a standalone Blue UDO into a detached JSON definition.
#[wasm_bindgen(js_name=parseOpcodeXml)]
pub fn parse_opcode_xml(xml: JsValue) -> Result<String, JsError> {
    let xml = xml
        .as_string()
        .ok_or_else(|| JsError::new("Blue UDO XML must be a string"))?;
    Ok(serde_json::to_string(&OpcodeDefinition::from_xml(&xml)?)?)
}

/// Parse complete Csound UDO declarations into an ordered detached JSON list.
#[wasm_bindgen(js_name=parseCsoundOpcodes)]
pub fn parse_csound_opcodes(source: JsValue) -> Result<String, JsError> {
    let source = source
        .as_string()
        .ok_or_else(|| JsError::new("Csound UDO source must be a string"))?;
    Ok(serde_json::to_string(&OpcodeDefinition::parse_csound(
        &source,
    )?)?)
}

fn decode_opcode_definition(input: JsValue) -> Result<OpcodeDefinition, JsError> {
    let json = input
        .as_string()
        .ok_or_else(|| JsError::new("UDO definition JSON must be a string"))?;
    Ok(serde_json::from_str(&json)?)
}

/// Serialize a detached JSON definition as standalone Blue UDO XML.
#[wasm_bindgen(js_name=writeOpcodeXml)]
pub fn write_opcode_xml(definition: JsValue) -> Result<String, JsError> {
    Ok(decode_opcode_definition(definition)?.to_xml())
}

/// Format a detached JSON definition as one Csound UDO declaration.
#[wasm_bindgen(js_name=formatOpcodeDefinitionSource)]
pub fn format_opcode_definition_source(definition: JsValue) -> Result<String, JsError> {
    Ok(decode_opcode_definition(definition)?.source())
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
