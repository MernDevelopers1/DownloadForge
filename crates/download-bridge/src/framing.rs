use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const MAX_MESSAGE_SIZE: u32 = 1024 * 1024; // 1 MB per Chromium/Firefox specs

#[derive(Error, Debug)]
pub enum FramingError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Message length ({0} bytes) exceeds maximum allowable size (1 MB)")]
    MessageTooLarge(u32),
    #[error("Unexpected end of stream while reading payload")]
    UnexpectedEof,
}

/// Reads a single native messaging frame (4-byte LE length prefix + payload).
/// Returns `Ok(None)` on clean EOF at the start of a message.
pub async fn read_frame<R>(reader: &mut R) -> Result<Option<Vec<u8>>, FramingError>
where
    R: AsyncRead + Unpin,
{
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(FramingError::Io(e)),
    }

    let length = u32::from_le_bytes(len_buf);
    if length > MAX_MESSAGE_SIZE {
        return Err(FramingError::MessageTooLarge(length));
    }

    let mut payload = vec![0u8; length as usize];
    reader.read_exact(&mut payload).await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            FramingError::UnexpectedEof
        } else {
            FramingError::Io(e)
        }
    })?;

    Ok(Some(payload))
}

/// Writes a single native messaging frame (4-byte LE length prefix + payload) and flushes the writer.
pub async fn write_frame<W>(writer: &mut W, payload: &[u8]) -> Result<(), FramingError>
where
    W: AsyncWrite + Unpin,
{
    let length = payload.len() as u32;
    if length > MAX_MESSAGE_SIZE {
        return Err(FramingError::MessageTooLarge(length));
    }

    let len_buf = length.to_le_bytes();
    writer.write_all(&len_buf).await?;
    writer.write_all(payload).await?;
    writer.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[tokio::test]
    async fn test_roundtrip_frame() {
        let original_payload = b"{\"action\":\"ping\",\"id\":42}";
        let mut buffer = Vec::new();

        write_frame(&mut buffer, original_payload).await.unwrap();

        // Length header must be 4 bytes
        assert_eq!(&buffer[..4], &(original_payload.len() as u32).to_le_bytes());

        let mut cursor = Cursor::new(buffer);
        let read_back = read_frame(&mut cursor).await.unwrap();

        assert_eq!(read_back, Some(original_payload.to_vec()));
    }

    #[tokio::test]
    async fn test_clean_eof() {
        let mut empty_cursor = Cursor::new(Vec::new());
        let res = read_frame(&mut empty_cursor).await.unwrap();
        assert_eq!(res, None);
    }

    #[tokio::test]
    async fn test_message_too_large() {
        let fake_len = (MAX_MESSAGE_SIZE + 100).to_le_bytes();
        let mut cursor = Cursor::new(fake_len.to_vec());
        let res = read_frame(&mut cursor).await;
        assert!(matches!(res, Err(FramingError::MessageTooLarge(_))));
    }
}
