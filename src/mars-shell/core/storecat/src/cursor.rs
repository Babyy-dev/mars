use crate::catalog::CatalogError;
use crate::layout::ListRef;
use crate::layout::StrRef;

const OVERRUN: &str = "a record runs past its section";

pub(crate) struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Cursor<'a> {
        Cursor { bytes, at: 0 }
    }

    pub(crate) fn starting_at(bytes: &'a [u8], at: usize) -> Cursor<'a> {
        Cursor { bytes, at }
    }

    pub(crate) fn array<const N: usize>(&mut self) -> Result<[u8; N], CatalogError> {
        let taken = self
            .at
            .checked_add(N)
            .and_then(|end| self.bytes.get(self.at..end))
            .ok_or(CatalogError::Damaged(OVERRUN))?;
        self.at += N;
        taken.try_into().map_err(|_| CatalogError::Damaged(OVERRUN))
    }

    pub(crate) fn skip(&mut self, len: usize) -> Result<(), CatalogError> {
        self.at = self
            .at
            .checked_add(len)
            .filter(|end| *end <= self.bytes.len())
            .ok_or(CatalogError::Damaged(OVERRUN))?;
        Ok(())
    }

    pub(crate) fn u8(&mut self) -> Result<u8, CatalogError> {
        Ok(u8::from_le_bytes(self.array()?))
    }

    pub(crate) fn u16(&mut self) -> Result<u16, CatalogError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub(crate) fn u32(&mut self) -> Result<u32, CatalogError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub(crate) fn i64(&mut self) -> Result<i64, CatalogError> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    pub(crate) fn str_ref(&mut self) -> Result<StrRef, CatalogError> {
        Ok(StrRef {
            offset: self.u32()?,
            len: self.u32()?,
        })
    }

    pub(crate) fn list_ref(&mut self) -> Result<ListRef, CatalogError> {
        Ok(ListRef {
            start: self.u32()?,
            count: self.u32()?,
        })
    }
}
