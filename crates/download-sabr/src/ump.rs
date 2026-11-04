//! Universal Media Packet (UMP) codec and framing implementation for Google Video SABR streaming.

use bytes::{Buf, Bytes, BytesMut};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum UmpPartId {
    Unknown = 0,
    OnesieHeader = 10,
    OnesieData = 11,
    OnesieEncryptedMedia = 12,
    MediaHeader = 20,
    Media = 21,
    MediaEnd = 22,
    Config = 30,
    LiveMetadata = 31,
    NextRequestPolicy = 35,
    FormatInitializationMetadata = 42,
    SabrRedirect = 43,
    SabrError = 44,
    SabrSeek = 45,
    ReloadPlayerResponse = 46,
    PlaybackStartPolicy = 47,
    AllowedCachedFormats = 48,
    SelectableFormats = 51,
    RequestIdentifier = 52,
    SabrContextUpdate = 57,
    StreamProtectionStatus = 58,
    SabrContextSendingPolicy = 59,
    SabrAck = 61,
    EndOfTrack = 62,
    SnackbarMessage = 67,
    CuepointList = 69,
}

impl From<u32> for UmpPartId {
    fn from(val: u32) -> Self {
        match val {
            10 => UmpPartId::OnesieHeader,
            11 => UmpPartId::OnesieData,
            12 => UmpPartId::OnesieEncryptedMedia,
            20 => UmpPartId::MediaHeader,
            21 => UmpPartId::Media,
            22 => UmpPartId::MediaEnd,
            30 => UmpPartId::Config,
            31 => UmpPartId::LiveMetadata,
            35 => UmpPartId::NextRequestPolicy,
            42 => UmpPartId::FormatInitializationMetadata,
            43 => UmpPartId::SabrRedirect,
            44 => UmpPartId::SabrError,
            45 => UmpPartId::SabrSeek,
            46 => UmpPartId::ReloadPlayerResponse,
            47 => UmpPartId::PlaybackStartPolicy,
            48 => UmpPartId::AllowedCachedFormats,
            51 => UmpPartId::SelectableFormats,
            52 => UmpPartId::RequestIdentifier,
            57 => UmpPartId::SabrContextUpdate,
            58 => UmpPartId::StreamProtectionStatus,
            59 => UmpPartId::SabrContextSendingPolicy,
            61 => UmpPartId::SabrAck,
            62 => UmpPartId::EndOfTrack,
            67 => UmpPartId::SnackbarMessage,
            69 => UmpPartId::CuepointList,
            _ => UmpPartId::Unknown,
        }
    }
}

/// Decodes Google's UMP VarInt from a byte slice.
/// Returns `Some((decoded_value, bytes_consumed))` or `None` if buffer is too short.
pub fn read_varint(buf: &[u8]) -> Option<(u32, usize)> {
    if buf.is_empty() {
        return None;
    }
    let first = buf[0];
    let len = if first < 128 {
        1
    } else if first < 192 {
        2
    } else if first < 224 {
        3
    } else if first < 240 {
        4
    } else {
        5
    };

    if buf.len() < len {
        return None;
    }

    let val = match len {
        1 => buf[0] as u32,
        2 => ((buf[0] & 0x3F) as u32) | ((buf[1] as u32) << 6),
        3 => ((buf[0] & 0x1F) as u32) | ((buf[1] as u32) << 5) | ((buf[2] as u32) << 13),
        4 => {
            ((buf[0] & 0x0F) as u32)
                | ((buf[1] as u32) << 4)
                | ((buf[2] as u32) << 12)
                | ((buf[3] as u32) << 20)
        }
        5 => {
            let b1 = buf[1] as u32;
            let b2 = buf[2] as u32;
            let b3 = buf[3] as u32;
            let b4 = buf[4] as u32;
            b1 | (b2 << 8) | (b3 << 16) | (b4 << 24)
        }
        _ => return None,
    };

    Some((val, len))
}

/// Encodes a value as Google's UMP VarInt into an output buffer.
pub fn write_varint(val: u32, out: &mut Vec<u8>) {
    if val < 128 {
        out.push(val as u8);
    } else if val < 16384 {
        out.push(((val & 0x3F) | 0x80) as u8);
        out.push((val >> 6) as u8);
    } else if val < 2097152 {
        out.push(((val & 0x1F) | 0xC0) as u8);
        out.push(((val >> 5) & 0xFF) as u8);
        out.push((val >> 13) as u8);
    } else if val < 268435456 {
        out.push(((val & 0x0F) | 0xE0) as u8);
        out.push(((val >> 4) & 0xFF) as u8);
        out.push(((val >> 12) & 0xFF) as u8);
        out.push((val >> 20) as u8);
    } else {
        out.push(0xF0);
        out.extend_from_slice(&val.to_le_bytes());
    }
}

/// An individual parsed UMP packet.
#[derive(Debug, Clone)]
pub struct UmpPart {
    pub part_type: UmpPartId,
    pub raw_type: u32,
    pub data: Bytes,
}

/// Streaming reader that reassembles fragmented UMP frames from TCP chunks.
pub struct UmpReader {
    buffer: BytesMut,
}

impl UmpReader {
    pub fn new() -> Self {
        Self {
            buffer: BytesMut::with_capacity(64 * 1024),
        }
    }

    /// Appends incoming TCP stream chunk to internal buffer.
    pub fn feed(&mut self, chunk: &[u8]) {
        self.buffer.extend_from_slice(chunk);
    }

    /// Extracts all complete UMP parts currently available in the buffer.
    pub fn next_part(&mut self) -> Option<UmpPart> {
        let mut offset = 0;
        let (raw_type, type_len) = read_varint(&self.buffer[offset..])?;
        offset += type_len;

        let (size, size_len) = read_varint(&self.buffer[offset..])?;
        offset += size_len;

        let total_needed = offset + (size as usize);
        if self.buffer.len() < total_needed {
            return None;
        }

        // Consume header
        self.buffer.advance(offset);
        // Extract payload data
        let payload = self.buffer.split_to(size as usize).freeze();

        Some(UmpPart {
            part_type: UmpPartId::from(raw_type),
            raw_type,
            data: payload,
        })
    }
}

impl Default for UmpReader {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_varint_roundtrip() {
        let test_values = [
            0, 1, 20, 21, 22, 127, 128, 255, 16383, 16384, 65535, 2097151, 2097152, 268435455,
            268435456, 1000000000,
        ];
        for &val in &test_values {
            let mut encoded = Vec::new();
            write_varint(val, &mut encoded);
            let (decoded, consumed) = read_varint(&encoded).expect("failed to decode varint");
            assert_eq!(decoded, val);
            assert_eq!(consumed, encoded.len());
        }
    }

    #[test]
    fn test_ump_framing_roundtrip() {
        let mut reader = UmpReader::new();
        let payload = b"Hello Google Video SABR!";

        let mut packet = Vec::new();
        write_varint(UmpPartId::Media as u32, &mut packet);
        write_varint(payload.len() as u32, &mut packet);
        packet.extend_from_slice(payload);

        // Feed half
        reader.feed(&packet[..10]);
        assert!(reader.next_part().is_none());

        // Feed remainder
        reader.feed(&packet[10..]);
        let part = reader.next_part().expect("expected complete UMP part");
        assert_eq!(part.part_type, UmpPartId::Media);
        assert_eq!(&part.data[..], payload);
    }
}
