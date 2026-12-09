//! Protobuf wire format, untyped: field number to raw values. Enough to read
//! agy's conversation rows without its schema. Fixed-width fields are skipped.

pub(super) enum Value<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

pub(super) struct Message<'a>(Vec<(u64, Value<'a>)>);

fn varint(buf: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..70).step_by(7) {
        let byte = *buf.get(*at)?;
        *at += 1;
        if shift < 64 {
            value |= u64::from(byte & 0x7f) << shift;
        }
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

impl<'a> Message<'a> {
    /// A truncated or odd message keeps the fields read before the break.
    pub(super) fn parse(buf: &'a [u8]) -> Self {
        let mut fields = Vec::new();
        let mut at = 0;
        while at < buf.len() {
            let Some(key) = varint(buf, &mut at) else {
                break;
            };
            let (field, wire) = (key >> 3, key & 7);
            match wire {
                0 => match varint(buf, &mut at) {
                    Some(v) => fields.push((field, Value::Varint(v))),
                    None => break,
                },
                2 => {
                    let Some(len) = varint(buf, &mut at) else {
                        break;
                    };
                    let Some(end) = usize::try_from(len).ok().and_then(|n| at.checked_add(n))
                    else {
                        break;
                    };
                    let Some(bytes) = buf.get(at..end) else {
                        break;
                    };
                    fields.push((field, Value::Bytes(bytes)));
                    at = end;
                }
                1 => at += 8,
                5 => at += 4,
                _ => break,
            }
        }
        Self(fields)
    }

    fn first(&self, field: u64) -> Option<&Value<'a>> {
        self.0.iter().find(|(f, _)| *f == field).map(|(_, v)| v)
    }

    pub(super) fn int(&self, field: u64) -> u64 {
        match self.first(field) {
            Some(Value::Varint(v)) => *v,
            _ => 0,
        }
    }

    pub(super) fn bytes(&self, field: u64) -> Option<&'a [u8]> {
        match self.first(field) {
            Some(Value::Bytes(b)) => Some(b),
            _ => None,
        }
    }

    pub(super) fn sub(&self, field: u64) -> Option<Message<'a>> {
        self.bytes(field).map(Message::parse)
    }

    pub(super) fn text(&self, field: u64) -> String {
        self.bytes(field)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }

    /// A repeated varint field, packed or not.
    pub(super) fn repeated(&self, field: u64) -> Vec<u64> {
        let mut out = Vec::new();
        for (f, value) in &self.0 {
            if *f != field {
                continue;
            }
            match value {
                Value::Varint(v) => out.push(*v),
                Value::Bytes(b) => {
                    let mut at = 0;
                    while let Some(v) = varint(b, &mut at) {
                        out.push(v);
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_varints_text_nested_and_packed_fields() {
        // field 1: bytes (field 2 varint 300), field 2: packed [1, 150], field 19: "gemini",
        // plus a fixed32 (field 7) and fixed64 (field 8) that must be skipped.
        let mut buf = vec![0x0a, 0x03, 0x10, 0xac, 0x02];
        buf.extend([0x12, 0x03, 0x01, 0x96, 0x01]);
        buf.extend([0x3d, 1, 2, 3, 4]);
        buf.extend([0x41, 1, 2, 3, 4, 5, 6, 7, 8]);
        buf.extend([0x9a, 0x01, 0x06]);
        buf.extend(b"gemini");
        let msg = Message::parse(&buf);
        assert_eq!(msg.sub(1).unwrap().int(2), 300);
        assert_eq!(msg.repeated(2), vec![1, 150]);
        assert_eq!(msg.text(19), "gemini");
        assert_eq!(msg.int(99), 0);
    }

    #[test]
    fn a_truncated_message_keeps_what_came_before() {
        let msg = Message::parse(&[0x08, 0x05, 0x12, 0x09, 0x01]);
        assert_eq!(msg.int(1), 5);
        assert!(msg.bytes(2).is_none());
        assert!(Message::parse(&[0x80]).bytes(1).is_none());
    }
}
