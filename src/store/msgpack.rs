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
        buf.extend(std::iter::once(FIX_ARRAY | self.field_count));
        1
    }
}

const FIX_ARRAY: u8 = 0x90;

impl Unpackable for MsgPackStruct {
    type Error = Error;

    fn unpack(buf: &[u8]) -> Result<(usize, Self), Self::Error> {
        let Some(b) = buf.get(0).copied() else {
            return Err(Error::BufferTooShort);
        };

        let field_count = b & 0x0f;

        if b & !field_count != FIX_ARRAY {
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

        if b & !field_count != FIX_ARRAY {
            return Err(Error::UnexpectedFormatTag);
        }

        Ok((1, Self { field_count }))
    }
}

#[inline]
fn pack<B: Extend<u8>, T: Packable>(buf: &mut B, item: &T) -> usize {
    item.pack(buf)
}

#[inline]
fn unpack<T>(buf: &[u8]) -> Result<(usize, T), Error>
    where T: Unpackable<Error = Error>,
{
    T::unpack(buf)
}

#[inline]
fn unpack_iter<T, I: Iterator<Item = u8>>(buf: I) -> Result<(usize, T), Error>
    where T: Unpackable<Error = Error>,
{
    T::unpack_iter(buf)
}

// nil marker, not exposed publicly from msgpacker
const NIL: u8 = 0xc0;

#[inline]
fn pack_opt<B: Extend<u8>, T: Packable>(buf: &mut B, item: &Option<T>) -> usize {
    if let Some(v) = item {
        v.pack(buf)
    } else {
        buf.extend(std::iter::once(NIL));
        1
    }
}

#[inline]
fn unpack_opt<T>(buf: &[u8]) -> Result<(usize, Option<T>), Error>
    where T: Unpackable<Error = Error>,
{
    let Some(b) = buf.get(0).copied() else { return Err(Error::BufferTooShort); };

    if b != NIL {
        let (read, arr) = T::unpack(buf)?;
        Ok((read, Some(arr)))
    } else {
        Ok((1, None))
    }
}

#[inline]
fn unpack_iter_opt<T, I: IntoIterator<Item = u8>>(buf: I) -> Result<(usize, Option<T>), Error>
    where T: Unpackable<Error = Error>,
{
    let mut buf = buf.into_iter().peekable();
    let Some(b) = buf.peek().copied() else { return Err(Error::BufferTooShort); };

    if b != NIL {
        let (read, arr) = T::unpack_iter(buf)?;
        Ok((read, Some(arr)))
    } else {
        Ok((1, None))
    }
}

#[inline]
fn pack_opt_arr<B: Extend<u8>, T: Packable>(buf: &mut B, item: &Option<Vec<T>>) -> usize {
    if let Some(v) = item {
        msgpacker::pack_array(buf, v)
    } else {
        buf.extend(std::iter::once(NIL));
        1
    }
}

#[inline]
fn unpack_opt_arr<T>(buf: &[u8]) -> Result<(usize, Option<Vec<T>>), Error>
    where T: Unpackable<Error = Error>,
{
    let Some(b) = buf.get(0).copied() else { return Err(Error::BufferTooShort); };

    if b != NIL {
        let (read, arr) = msgpacker::unpack_array(buf)?;
        Ok((read, Some(arr)))
    } else {
        Ok((1, None))
    }
}

#[inline]
fn unpack_iter_opt_arr<T, I: IntoIterator<Item = u8>>(buf: I) -> Result<(usize, Option<Vec<T>>), Error>
    where T: Unpackable<Error = Error>,
{
    let mut buf = buf.into_iter().peekable();
    let Some(b) = buf.peek().copied() else { return Err(Error::BufferTooShort); };

    if b != NIL {
        let (read, arr) = msgpacker::unpack_array_iter(buf)?;
        Ok((read, Some(arr)))
    } else {
        Ok((1, None))
    }
}

#[inline]
fn pack_lv<B: Extend<u8>>(buf: &mut B, item: &(usize, usize)) -> usize {
    let mut n = 1;
    buf.extend(std::iter::once(0x92));

    n += item.0.pack(buf);
    n += item.1.pack(buf);

    n
}

#[inline]
fn unpack_lv(mut buf: &[u8]) -> Result<(usize, (usize, usize)), Error> {
    let Some(b) = buf.get(0).copied() else { return Err(Error::BufferTooShort); };
    
    if b & FIX_ARRAY != FIX_ARRAY {
        return Err(Error::UnexpectedFormatTag);
    } else if b & 0x0f != 2 {
        return Err(Error::UnexpectedBinLength);
    }

    let mut n = 1;
    buf = &buf[1..];
    let (r, f) = usize::unpack(buf)?;
    n += r;
    buf = &buf[r..];
    let (r, s) = usize::unpack(buf)?;
    n += r;
    
    Ok((n, (f, s)))
}

#[inline]
fn unpack_lv_iter<I: IntoIterator<Item = u8>>(buf: I) -> Result<(usize, (usize, usize)), Error> {
    let mut buf = buf.into_iter().peekable();
    let Some(b) = buf.peek().copied() else { return Err(Error::BufferTooShort); };
    
    if b & FIX_ARRAY != FIX_ARRAY {
        return Err(Error::UnexpectedFormatTag);
    } else if b & 0x0f != 2 {
        return Err(Error::UnexpectedBinLength);
    }

    let mut n = 1;
    buf.next();
    
    let (r, f) = usize::unpack_iter(&mut buf)?;
    n += r;
    let (r, s) = usize::unpack_iter(&mut buf)?;
    n += r;
    
    Ok((n, (f, s)))
}

macro_rules! msgpack {
    ($typ:ty, $field_count:literal, [$($field:ident => [$pack:path, $unpack:path, $unpack_iter:path]),+]) => {
        impl Packable for $typ {
            fn pack<T: Extend<u8>>(&self, buf: &mut T) -> usize {
                let mut n = 0;
                let mps = mp_struct::<$field_count>();
                n += mps.pack(buf);

                $(
                    n += $pack(buf, &self.$field);
                )+

                n
            }
        }

        impl Unpackable for $typ {
            type Error = Error;

            #[allow(unused_assignments)] // ignore false positive
            fn unpack(mut buf: &[u8]) -> Result<(usize, Self), Self::Error> {
                let (r, mps) = MsgPackStruct::unpack(buf)?;

                if mps.field_count != $field_count {
                    return Err(Error::UnexpectedBinLength);
                }

                let mut bc = r;
                buf = &buf[r..];

                $(
                    let (r, $field) = $unpack(buf)?;
                    bc += r;
                    buf = &buf[r..];
                )+

                Ok((bc, Self {
                    $($field),+
                }))
            }

            fn unpack_iter<I>(bytes: I) -> Result<(usize, Self), Self::Error>
            where
                I: IntoIterator<Item = u8>,
            {
                let mut buf = bytes.into_iter();
                let (r, mps) = MsgPackStruct::unpack_iter(&mut buf)?;

                if mps.field_count != $field_count {
                    return Err(Error::UnexpectedBinLength);
                }

                let mut bc = r;

                $(
                    let (r, $field) = $unpack_iter(&mut buf)?;
                    bc += r;
                )+

                Ok((bc, Self {
                    $($field),+
                }))
            }
        }
    }
}

use crate::{
    store::base,
};

msgpack!(base::Store, 1, [licenses => [msgpacker::pack_map, msgpacker::unpack_map, msgpacker::unpack_map_iter]]);
msgpack!(base::LicenseEntry, 4, [
    original => [pack, unpack, unpack_iter],
    aliases => [msgpacker::pack_array, msgpacker::unpack_array, msgpacker::unpack_array_iter],
    headers => [msgpacker::pack_array, msgpacker::unpack_array, msgpacker::unpack_array_iter],
    alternates => [msgpacker::pack_array, msgpacker::unpack_array, msgpacker::unpack_array_iter]
]);
msgpack!(crate::ngram::NgramSet, 3, [
    map => [msgpacker::pack_map, msgpacker::unpack_map, msgpacker::unpack_map_iter],
    n => [pack, unpack, unpack_iter],
    size => [pack, unpack, unpack_iter]
]);

msgpack!(crate::TextData, 4, [
    match_data => [pack, unpack, unpack_iter],
    lines_view => [pack_lv, unpack_lv, unpack_lv_iter],
    lines_normalized => [pack_opt_arr, unpack_opt_arr, unpack_iter_opt_arr],
    text_processed => [pack_opt, unpack_opt, unpack_iter_opt]
]);