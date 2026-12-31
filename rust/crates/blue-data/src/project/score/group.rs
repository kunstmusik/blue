//! The timeline preserves group order. Track rows use explicit host identities.
use super::{Element, GenericInstrument, Object, Result, SoundLayer, Writer};
use std::collections::HashSet;

#[derive(Retained, Clone, Debug)]
pub(super) enum Group {
    Poly(Box<Object>),
    Patterns(super::patterns::Patterns),
    Tracks {
        name: String,
        id: String,
        height: i64,
        layers: Vec<SoundLayer>,
    },
}

impl Group {
    pub fn read_tracks(
        node: &Element,
        ids: &mut HashSet<String>,
        context: &super::TimeContext,
        instrument_prefix: &str,
        warnings: &mut Vec<super::Issue>,
    ) -> Result<Self> {
        node.shape(
            &["name", "uniqueId"],
            &["defaultHeightIndex", "tracks"],
            &[],
        )?;
        let id = node.require_attr("uniqueId")?.to_owned();
        if id.trim().is_empty() || !ids.insert(id.clone()) {
            return Err(node.unsupported("missing or duplicate group ID"));
        }
        let mut layers = vec![];
        if let Some(tracks) = node.one("tracks") {
            tracks.shape(&[], &["track"], &["track"])?;
            for track in &tracks.children {
                let mut layer = SoundLayer::read(track, context, warnings)?;
                let key = layer.id.as_ref().unwrap();
                if key.trim().is_empty() || !ids.insert(key.clone()) {
                    return Err(track.unsupported("missing or duplicate track ID"));
                }
                if let Some(instrument) = track.one("instrument") {
                    let prefix = format!("{instrument_prefix}-{key}-instrument");
                    layer.instrument = Some(Box::new(GenericInstrument::read(
                        instrument, warnings, &prefix,
                    )?));
                }
                layers.push(layer);
            }
        }
        Ok(Self::Tracks {
            name: node.attr("name").unwrap_or("Track Layer Group").into(),
            id,
            height: node
                .one("defaultHeightIndex")
                .map(|f| f.integer(0, i32::MAX.into()))
                .transpose()?
                .unwrap_or(0),
            layers,
        })
    }
    pub fn objects(&self) -> Box<dyn Iterator<Item = &Object> + '_> {
        match self {
            Self::Patterns(p) => Box::new(p.rows.iter().map(|r| &r.object)),
            Self::Poly(o) => Box::new(std::iter::once(o.as_ref())),
            Self::Tracks { layers, .. } => Box::new(layers.iter().flat_map(|l| &l.objects)),
        }
    }
    pub fn objects_mut(&mut self) -> Box<dyn Iterator<Item = &mut Object> + '_> {
        match self {
            Self::Patterns(p) => Box::new(p.rows.iter_mut().map(|r| &mut r.object)),
            Self::Poly(o) => Box::new(std::iter::once(o.as_mut())),
            Self::Tracks { layers, .. } => Box::new(layers.iter_mut().flat_map(|l| &mut l.objects)),
        }
    }
    pub fn write(&self, w: &mut Writer) {
        match self {
            Self::Patterns(p) => p.write(w),
            Self::Poly(o) => o.write(w, None),
            Self::Tracks {
                name,
                id,
                height,
                layers,
            } => {
                w.open("trackLayerGroup", &[("name", name), ("uniqueId", id)]);
                w.leaf("defaultHeightIndex", height);
                if layers.is_empty() {
                    w.empty("tracks", &[])
                } else {
                    w.open("tracks", &[]);
                    for layer in layers {
                        layer.write(w);
                    }
                    w.close("tracks");
                }
                w.close("trackLayerGroup");
            }
        }
    }
}
