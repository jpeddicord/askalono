// Copyright 2018 Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

use std::{io::copy, io::prelude::*};

use anyhow::Error;
use log::info;
use msgpacker::{Packable, Unpackable};

use crate::store::base::Store;

const CACHE_VERSION: &[u8] = b"askalono-04";

impl Store {
    /// Create a store from a cache file.
    ///
    /// This method is highly useful for quickly loading a cache, as creating
    /// one from text data is rather slow. This method can typically load
    /// the full SPDX set from disk in 200-300 ms. The cache will be
    /// sanity-checked to ensure it was generated with a similar version of
    /// askalono.
    pub fn from_cache<R>(mut readable: R) -> Result<Store, Error>
    where
        R: Read + Sized,
    {
        let mut header = [0u8; 11];
        readable.read_exact(&mut header)?;

        if header != CACHE_VERSION {
            anyhow::bail!(
                "cache version mismatch; expected '{}', found '{}'",
                String::from_utf8_lossy(CACHE_VERSION),
                String::from_utf8_lossy(&header)
            );
        }

        let cr = CacheReader::new(readable)?;
        let (_, store) = Self::unpack_iter(cr)?;
        Ok(store)
    }

    /// Serialize the current store.
    ///
    /// The output will be a MessagePack'd gzip'd or zstd'd binary stream that should be
    /// written to disk.
    pub fn to_cache<W>(&self, mut writable: W) -> Result<(), Error>
    where
        W: Write + Sized,
    {
        let buf = {
            // This currently sits around 3.7MiB, so go up to 4 to fit comfortably
            let mut buf = Vec::with_capacity(4 * 1024 * 1024);
            self.pack(&mut buf);
            buf
        };

        info!("Pre-compressed output is {} bytes", buf.len());

        writable.write_all(CACHE_VERSION)?;

        #[cfg(not(feature = "gzip"))]
        let mut enc = zstd::Encoder::new(writable, 21)?;
        #[cfg(feature = "gzip")]
        let mut enc = flate2::write::GzEncoder::new(writable, flate2::Compression::default());

        copy(&mut buf.as_slice(), &mut enc)?;
        enc.finish()?;

        Ok(())
    }
}

/// `msgpacker` only supports byte slices or an iterator over individual bytes,
/// so this just implements an iterator over the compressed cache file which
/// is pretty terrible, so might be worth just decoding the entire file at once
struct CacheReader<'r, R> {
    buf: [u8; 8 * 1024],
    #[cfg(not(feature = "gzip"))]
    inner: zstd::Decoder<'r, std::io::BufReader<R>>,
    #[cfg(feature = "gzip")]
    inner: flate2::read::GzDecoder<R>,
    index: usize,
    len: usize,
    #[cfg(feature = "gzip")]
    _marker: std::marker::PhantomData<&'r ()>,
}

impl<R: Read + Sized> CacheReader<'_, R> {
    fn new(r: R) -> std::io::Result<Self> {
        #[cfg(not(feature = "gzip"))]
        let mut inner = zstd::Decoder::new(r)?;
        #[cfg(feature = "gzip")]
        let mut inner = flate2::read::GzDecoder::new(r);

        let mut buf = [0u8; 8 * 1024];
        let len = inner.read(&mut buf)?;

        Ok(Self {
            inner,
            buf,
            len,
            index: 0,
            #[cfg(feature = "gzip")]
            _marker: Default::default(),
        })
    }
}

impl<R: Read + Sized> Iterator for CacheReader<'_, R> {
    type Item = u8;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.len {
            self.len = self.inner.read(&mut self.buf).ok()?;

            if self.len == 0 {
                return None;
            }

            self.index = 0;
        }

        let b = self.buf[self.index];
        self.index += 1;
        Some(b)
    }
}
