//! One Claude Code transcript line, parsed once for everything the history
//! reader needs: the reply's tokens, the project folder and leak counts.
//! Tool inputs other than a shell command are skipped while parsing, never
//! built, which keeps a cold read of gigabytes of transcripts fast.

use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::Tokens;
use crate::providers::timefmt::parse_iso_to_unix;

/// (dedup hash, unix seconds, model, tokens) for one assistant reply.
pub(super) type Reply = (Option<u64>, i64, String, Tokens);

/// A transcript line with the fields the history reader and the leak counts use.
#[derive(Deserialize)]
pub(super) struct ClaudeLine {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    #[serde(rename = "isMeta")]
    pub is_meta: Option<bool>,
    pub timestamp: Option<String>,
    #[serde(rename = "requestId")]
    pub request_id: Option<String>,
    pub cwd: Option<String>,
    pub message: Option<ClaudeMessage>,
}

#[derive(Deserialize)]
pub(super) struct ClaudeMessage {
    pub id: Option<String>,
    pub model: Option<String>,
    pub usage: Option<ClaudeUsage>,
    pub content: Option<Content>,
}

#[derive(Deserialize)]
pub(super) struct ClaudeUsage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_read_input_tokens: Option<u64>,
    pub cache_creation_input_tokens: Option<u64>,
}

/// A message's content: a plain string, a list of blocks, or anything else (ignored).
pub(super) enum Content {
    Text(String),
    Blocks(Vec<Block>),
    Other,
}

/// The fields of a content block the leak counts read. Values stay loose so an
/// odd block cannot fail the whole line; everything else is skipped.
#[derive(Deserialize)]
pub(super) struct Block {
    #[serde(rename = "type")]
    pub kind: Option<Value>,
    pub id: Option<Value>,
    pub name: Option<Value>,
    pub text: Option<Value>,
    pub input: Option<BlockInput>,
}

#[derive(Deserialize)]
pub(super) struct BlockInput {
    pub command: Option<Value>,
}

impl<'de> Deserialize<'de> for Content {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(ContentVisitor)
    }
}

struct ContentVisitor;

impl<'de> Visitor<'de> for ContentVisitor {
    type Value = Content;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("message content")
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Content, E> {
        Ok(Content::Text(v.to_owned()))
    }

    fn visit_string<E: de::Error>(self, v: String) -> Result<Content, E> {
        Ok(Content::Text(v))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Content, A::Error> {
        let mut blocks = Vec::new();
        while let Some(block) = seq.next_element::<MaybeBlock>()? {
            blocks.extend(block.0);
        }
        Ok(Content::Blocks(blocks))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Content, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(Content::Other)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Content, E> {
        Ok(Content::Other)
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Content, E> {
        Ok(Content::Other)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Content, E> {
        Ok(Content::Other)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Content, E> {
        Ok(Content::Other)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Content, E> {
        Ok(Content::Other)
    }
}

/// A list element that is a block, or `None` for anything that is not an object.
struct MaybeBlock(Option<Block>);

impl<'de> Deserialize<'de> for MaybeBlock {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = MaybeBlock;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a content block")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<MaybeBlock, A::Error> {
                Block::deserialize(de::value::MapAccessDeserializer::new(map))
                    .map(|b| MaybeBlock(Some(b)))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<MaybeBlock, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(MaybeBlock(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<MaybeBlock, E> {
                Ok(MaybeBlock(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<MaybeBlock, E> {
                Ok(MaybeBlock(None))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<MaybeBlock, E> {
                Ok(MaybeBlock(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<MaybeBlock, E> {
                Ok(MaybeBlock(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<MaybeBlock, E> {
                Ok(MaybeBlock(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<MaybeBlock, E> {
                Ok(MaybeBlock(None))
            }
        }
        d.deserialize_any(V)
    }
}

#[derive(Deserialize)]
struct Line {
    timestamp: Option<String>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    model: Option<String>,
    usage: Option<ClaudeUsage>,
}

/// The reply a parsed transcript line records, if it is one.
pub(super) fn reply_of(line: &ClaudeLine, since: i64) -> Option<Reply> {
    let message = line.message.as_ref()?;
    let usage = message.usage.as_ref()?;
    reply(
        line.timestamp.as_deref(),
        message.model.as_deref(),
        message.id.as_deref(),
        line.request_id.as_deref(),
        usage,
        since,
    )
}

/// (dedup hash, unix seconds, model, tokens) for one assistant reply.
pub(super) fn parse(raw: &[u8], since: i64) -> Option<Reply> {
    let line: Line = serde_json::from_slice(raw).ok()?;
    let message = line.message?;
    let usage = message.usage.as_ref()?;
    reply(
        line.timestamp.as_deref(),
        message.model.as_deref(),
        message.id.as_deref(),
        line.request_id.as_deref(),
        usage,
        since,
    )
}

/// A reply from its parts.
fn reply(
    timestamp: Option<&str>,
    model: Option<&str>,
    id: Option<&str>,
    request_id: Option<&str>,
    usage: &ClaudeUsage,
    since: i64,
) -> Option<Reply> {
    let model = model.filter(|m| !m.is_empty() && *m != "<synthetic>")?;
    let at = parse_iso_to_unix(timestamp?)?;
    if at < since {
        return None;
    }
    let hash = match (id, request_id) {
        (None, None) => None,
        (id, req) => {
            let digest = Sha256::digest(format!("{}|{}", id.unwrap_or(""), req.unwrap_or("")));
            Some(u64::from_le_bytes(digest[..8].try_into().ok()?))
        }
    };
    let tokens = Tokens {
        input: usage.input_tokens.unwrap_or(0),
        output: usage.output_tokens.unwrap_or(0),
        cache_read: usage.cache_read_input_tokens.unwrap_or(0),
        cache_write: usage.cache_creation_input_tokens.unwrap_or(0),
        requests: 1,
        cents: 0.0,
    };
    Some((hash, at, model.to_string(), tokens))
}
