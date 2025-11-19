//! Centralizes the de/serialization of the various pieces of data in a `Store`
//!
//! Unfortunately `msgpacker` has a few incompatibilities with rmp-serde, so we
//! just do manual implementations rather than the use the derive macro, so that
//! we have full backwards compatibility with stores serialized with rmp-serde

use msgpacker::{Error, Packable, Unpackable};

/// Backwards compat util
///
/// msgpacker doesn't emit structs the same way as rmp-serde, the default for
/// rmp-serde is to emit structs as a tuple prepended with the length, so this
/// is a simple utility to preserve backwards compatibility with cached stores
///
/// Since we have total knowledge of the types used we can just special case
/// this implementation because no types have more than 16 fields, which means
/// each struct is just 1 byte extra
struct MsgPackStruct {
    pub field_count: u8,
}

const fn mp_struct<const N: u8>() -> MsgPackStruct {
    assert!(N <= 0x0f);
    MsgPackStruct { field_count: N }
}

impl Packable for MsgPackStruct {
    fn pack<T>(&self, buf: &mut T) -> usize
    where
        T: Extend<u8>,
    {
        buf.extend(std::iter::once(0x80 | self.field_count));
        1
    }
}

impl Unpackable for MsgPackStruct {
    type Error = Error;

    fn unpack(buf: &[u8]) -> Result<(usize, Self), Self::Error> {
        let Some(b) = buf.get(0).copied() else {
            return Err(Error::BufferTooShort);
        };

        let field_count = b & 0x0f;

        if b & !field_count != 0x80 {
            return Err(Error::UnexpectedFormatTag);
        }

        Ok((1, Self { field_count }))
    }

    fn unpack_iter<I>(bytes: I) -> Result<(usize, Self), Self::Error>
    where
        I: IntoIterator<Item = u8>,
    {
        let Some(b) = bytes.into_iter().next() else {
            return Err(Error::BufferTooShort);
        };

        let field_count = b & 0x0f;

        if b & !field_count != 0x80 {
            return Err(Error::UnexpectedFormatTag);
        }

        Ok((1, Self { field_count }))
    }
}

macro_rules! unpack_mps {
    ($expected:expr, $buf:expr, $n:expr) => {
        let (r, mps) = MsgPackStruct::unpack($buf)?;

        if mps.field_count != $expected {
            return Err(Error::UnexpectedBinLength);
        }

        $n += r;
        $buf = &$buf[1..];
    };
}

macro_rules! unpack_mps_iter {
    ($expected:expr, $buf:expr, $n:expr) => {
        let (r, mps) = MsgPackStruct::unpack_iter(&mut $buf)?;

        if mps.field_count != $expected {
            return Err(Error::UnexpectedBinLength);
        }

        $n += r;
    };
}

impl Packable for crate::Store {
    fn pack<T>(&self, buf: &mut T) -> usize
    where
        T: Extend<u8>,
    {
        let mps = mp_struct::<1>();

        let mut n = 0;

        n += mps.pack(buf);
        n += msgpacker::pack_map(buf, &self.licenses);

        n
    }
}

impl Unpackable for crate::Store {
    type Error = Error;

    fn unpack(mut buf: &[u8]) -> Result<(usize, Self), Self::Error> {
        let mut n = 0;
        unpack_mps!(1, buf, n);
    }

    fn unpack_iter<I>(bytes: I) -> Result<(usize, Self), Self::Error>
    where
        I: IntoIterator<Item = u8>,
    {
        let mut n = 0;
        let mut buf = bytes.into_iter();
        unpack_mps!(1, buf, n);
    }
}
