use std::io;
use std::path::Path;

use bytes::{BufMut as _, BytesMut};
use serde::ser::{SerializeSeq, Serializer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
pub struct Rating {
    pub score: i64,
    pub count: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatasetItem {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub price: i64,
    pub quantity: i64,
    pub active: bool,
    pub tags: Vec<String>,
    pub rating: Rating,
}

#[derive(Serialize)]
struct OutRating {
    score: i64,
    count: i64,
}

#[derive(Serialize)]
struct OutItem<'a> {
    id: i64,
    name: &'a str,
    category: &'a str,
    price: i64,
    quantity: i64,
    active: bool,
    tags: &'a [String],
    rating: OutRating,
    total: i64,
}

struct ItemsSeq<'a> {
    items: &'a [DatasetItem],
    multiplier: i64,
}

impl Serialize for ItemsSeq<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.items.len()))?;
        for it in self.items {
            seq.serialize_element(&OutItem {
                id: it.id,
                name: &it.name,
                category: &it.category,
                price: it.price,
                quantity: it.quantity,
                active: it.active,
                tags: &it.tags,
                rating: OutRating {
                    score: it.rating.score,
                    count: it.rating.count,
                },
                total: it
                    .price
                    .wrapping_mul(it.quantity)
                    .wrapping_mul(self.multiplier),
            })?;
        }
        seq.end()
    }
}

#[derive(Serialize)]
struct OutResponse<'a> {
    items: ItemsSeq<'a>,
    count: usize,
}

pub fn load_dataset(path: &Path) -> Result<Vec<DatasetItem>, String> {
    match std::fs::read(path) {
        Ok(raw) => serde_json::from_slice(&raw)
            .map_err(|e| format!("failed to parse {}: {e}", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("failed to read {}: {e}", path.display())),
    }
}

pub fn serialize_items_into(items: &[DatasetItem], multiplier: i64, out: &mut BytesMut) {
    out.clear();
    let est = items.len().saturating_mul(192).saturating_add(32);
    if out.capacity() < est {
        out.reserve(est - out.capacity());
    }
    let resp = OutResponse {
        items: ItemsSeq { items, multiplier },
        count: items.len(),
    };
    let _ = serde_json::to_writer(out.writer(), &resp);
}
